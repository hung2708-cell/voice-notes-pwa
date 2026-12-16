import createModule from "./whisper/shout.wasm.js";

const DB_NAME = "voice_notes_whisper_models";
const DB_VERSION = 1;
const STORE_NAME = "models";
const MODEL_VFS_NAME = "model.bin";

const MODELS = {
  "tiny-q5": {
    id: "tiny-q5",
    filename: "ggml-tiny-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin",
    approxMB: 32,
  },
  "base-q5": {
    id: "base-q5",
    filename: "ggml-base-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin",
    approxMB: 60,
  },
};

let Module = null;
let isModelInitialized = false;
let currentModelId = null;
let pendingResolve = null;

function getSafeThreadCount() {
  const isSafari = /^((?!chrome|android).)*safari/i.test(navigator.userAgent || "");
  if (isSafari) return 2;
  const cores = navigator.hardwareConcurrency || 2;
  return Math.max(2, Math.min(4, cores));
}

function openModelDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = (e) => {
      const db = e.target.result;
      if (!db.objectStoreNames.contains(STORE_NAME)) {
        db.createObjectStore(STORE_NAME, { keyPath: "id" });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error || new Error("Không thể mở IndexedDB"));
  });
}

async function getModelFromIdb(modelId) {
  const db = await openModelDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, "readonly");
    const store = tx.objectStore(STORE_NAME);
    const req = store.get(modelId);
    req.onsuccess = () => resolve(req.result ? req.result.buffer : null);
    req.onerror = () => reject(req.error);
  });
}

async function saveModelToIdb(modelId, buffer) {
  try {
    const db = await openModelDb();
    await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE_NAME, "readwrite");
      const store = tx.objectStore(STORE_NAME);
      const req = store.put({ id: modelId, buffer, savedAt: Date.now() });
      req.onsuccess = () => resolve();
      req.onerror = () => reject(req.error);
    });
  } catch (err) {
    // Non-fatal if storage quota is full; model is still usable for this session
    console.warn("IndexedDB save warning:", err);
  }
}

async function downloadModelWithProgress(model) {
  if (!navigator.onLine) {
    throw new Error("Không có kết nối mạng để tải model AI lần đầu.");
  }

  const resp = await fetch(model.url);
  if (!resp.ok) {
    throw new Error(`Tải model thất bại (HTTP ${resp.status})`);
  }

  const contentLength = Number(resp.headers.get("content-length") || 0);
  const totalBytes = contentLength > 0 ? contentLength : model.approxMB * 1024 * 1024;

  if (!resp.body) {
    const buf = await resp.arrayBuffer();
    self.postMessage({ type: "download_progress", percent: 100 });
    return buf;
  }

  const reader = resp.body.getReader();
  const chunks = [];
  let received = 0;
  let lastPct = -1;

  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    received += value.byteLength;

    const pct = Math.min(99, Math.round((received / totalBytes) * 100));
    if (pct !== lastPct) {
      lastPct = pct;
      self.postMessage({
        type: "download_progress",
        percent: pct,
        loadedMB: (received / (1024 * 1024)).toFixed(1),
        totalMB: (totalBytes / (1024 * 1024)).toFixed(0),
      });
    }
  }

  const merged = new Uint8Array(received);
  let offset = 0;
  for (const chunk of chunks) {
    merged.set(chunk, offset);
    offset += chunk.byteLength;
  }

  self.postMessage({ type: "download_progress", percent: 100 });
  return merged.buffer;
}

async function loadModel(modelId) {
  const model = MODELS[modelId] || MODELS["tiny-q5"];

  if (typeof SharedArrayBuffer === "undefined") {
    throw new Error(
      "Trình duyệt chưa kích hoạt SharedArrayBuffer. Hãy tải lại trang để kích hoạt chế độ offline."
    );
  }

  self.postMessage({ type: "status", mode: "loading", text: "Đang kiểm tra model..." });

  let modelBuffer = await getModelFromIdb(model.id);
  if (!modelBuffer) {
    self.postMessage({ type: "status", mode: "loading", text: `Đang tải model (${model.approxMB}MB)...` });
    modelBuffer = await downloadModelWithProgress(model);
    await saveModelToIdb(model.id, modelBuffer);
  } else {
    self.postMessage({ type: "status", mode: "loading", text: "Đang nạp model từ bộ nhớ..." });
  }

  if (!Module) {
    const onTranscribedHandler = (result) => {
      if (pendingResolve) {
        const resolve = pendingResolve;
        pendingResolve = null;
        resolve(result);
      }
    };
    Module = await createModule({
      print: () => {},
      printErr: (msg) => console.debug("[whisper.wasm]", msg),
      onTranscribed: onTranscribedHandler,
      onProgress: () => {},
      onNewSegment: () => {},
      onCanceled: () => {},
    });
    Module.onTranscribed = onTranscribedHandler;
    Module.onProgress = Module.onProgress || (() => {});
    Module.onNewSegment = Module.onNewSegment || (() => {});
    Module.onCanceled = Module.onCanceled || (() => {});
  }

  if (isModelInitialized) {
    try {
      Module.free();
    } catch (_) {}
    try {
      Module.FS_unlink(MODEL_VFS_NAME);
    } catch (_) {}
    isModelInitialized = false;
  }

  const u8 = new Uint8Array(modelBuffer);
  Module.FS_createDataFile("/", MODEL_VFS_NAME, u8, true, true);
  Module.init(MODEL_VFS_NAME, "");

  isModelInitialized = true;
  currentModelId = model.id;
  self.postMessage({ type: "ready", modelId: model.id });
}

function extractTranscriptText(result) {
  if (!result) return "";
  if (typeof result === "string") return result;
  if (Array.isArray(result.transcription)) {
    return result.transcription
      .map((seg) => (seg && typeof seg.text === "string" ? seg.text : ""))
      .join(" ")
      .trim();
  }
  if (typeof result.text === "string") return result.text.trim();
  return "";
}

async function transcribeChunk(jobId, audioFloat32, isPartial) {
  if (!isModelInitialized || !Module) {
    throw new Error("Model Whisper chưa được nạp.");
  }

  const threads = getSafeThreadCount();
  const result = await new Promise((resolve, reject) => {
    pendingResolve = resolve;
    try {
      // (audioPcm, lang, threads, translate, max_len, split_on_word, suppress_non_speech, token_timestamps)
      Module.transcribe(audioFloat32, "vi", threads, false, 0, false, true, false);
    } catch (err) {
      pendingResolve = null;
      reject(err);
    }
  });

  const text = extractTranscriptText(result);
  self.postMessage({ type: "transcript", jobId, text, isPartial: !!isPartial });
}

self.onmessage = async (event) => {
  const data = event.data || {};
  try {
    if (data.type === "init") {
      if (isModelInitialized && currentModelId === data.modelId) {
        self.postMessage({ type: "ready", modelId: currentModelId });
        return;
      }
      await loadModel(data.modelId || "tiny-q5");
    } else if (data.type === "transcribe") {
      await transcribeChunk(data.jobId, data.audio, data.isPartial);
    }
  } catch (err) {
    self.postMessage({
      type: "error",
      jobId: data.jobId || null,
      message: err && err.message ? err.message : "Lỗi xử lý Whisper WASM",
    });
  }
};
