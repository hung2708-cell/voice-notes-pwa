/**
 * Phase 3: STT Worker Orchestrator & FIFO Transcription Queue.
 */
(function () {
  const MODEL_STORAGE_KEY = "voice_notes_whisper_model_v1";
  let worker = null;
  let isReady = false;
  let isInitializing = false;
  let isProcessing = false;
  let nextJobId = 1;
  const queue = [];
  let hooks = null;

  function getSelectedModel() {
    try {
      return localStorage.getItem(MODEL_STORAGE_KEY) || "tiny-q5";
    } catch (_) {
      return "tiny-q5";
    }
  }

  function setSelectedModel(modelId) {
    try {
      localStorage.setItem(MODEL_STORAGE_KEY, modelId);
    } catch (_) {}
  }

  function ensureWorker() {
    if (worker) return worker;
    worker = new Worker("js/worker.js", { type: "module" });
    worker.onmessage = (event) => {
      const msg = event.data || {};
      if (!hooks) return;

      if (msg.type === "status") {
        hooks.onStatus(msg.mode, msg.text);
      } else if (msg.type === "download_progress") {
        hooks.onProgress(msg.percent, msg.loadedMB || "", msg.totalMB || "");
      } else if (msg.type === "ready") {
        isReady = true;
        isInitializing = false;
        hooks.onReady(msg.modelId);
        processNextInQueue();
      } else if (msg.type === "transcript") {
        isProcessing = false;
        if (msg.isPartial) {
          if (hooks.onPartial) hooks.onPartial(msg.text || "");
        } else {
          hooks.onTranscript(msg.text || "");
        }
        processNextInQueue();
      } else if (msg.type === "error") {
        isInitializing = false;
        isProcessing = false;
        hooks.onError(msg.message || "Lỗi nhận dạng giọng nói");
        if (msg.jobId) {
          processNextInQueue();
        }
      }
    };
    worker.onerror = (err) => {
      isInitializing = false;
      isProcessing = false;
      if (hooks) {
        hooks.onError("Worker AI gặp sự cố: " + (err.message || "Không xác định"));
      }
    };
    return worker;
  }

  function initModel(modelId, callbacks) {
    hooks = callbacks || hooks;
    const target = modelId || getSelectedModel();
    setSelectedModel(target);
    isReady = false;
    isInitializing = true;
    const w = ensureWorker();
    w.postMessage({ type: "init", modelId: target });
  }

  function enqueueAudio(float32Chunk) {
    if (!float32Chunk || float32Chunk.length === 0) return;
    queue.push({ id: nextJobId++, audio: float32Chunk });
    processNextInQueue();
  }

  function enqueuePartial(float32Chunk) {
    if (!isReady || isProcessing || queue.length > 0) return;
    if (!float32Chunk || float32Chunk.length === 0) return;
    isProcessing = true;
    const w = ensureWorker();
    const copy = new Float32Array(float32Chunk);
    w.postMessage({ type: "transcribe", jobId: nextJobId++, audio: copy, isPartial: true }, [copy.buffer]);
  }

  function processNextInQueue() {
    if (!isReady || isProcessing || queue.length === 0) return;
    isProcessing = true;
    const job = queue.shift();
    if (hooks && hooks.onStatus) {
      hooks.onStatus("loading", "Đang dịch chữ...");
    }
    const w = ensureWorker();
    // Transfer the underlying buffer if safe, or copy to keep main thread clean
    const copy = new Float32Array(job.audio);
    w.postMessage({ type: "transcribe", jobId: job.id, audio: copy }, [copy.buffer]);
  }

  window.voiceStt = {
    initModel,
    enqueueAudio,
    enqueuePartial,
    getSelectedModel,
    setSelectedModel,
    isReady: () => isReady,
    isIdle: () => isReady && !isProcessing && queue.length === 0,
    isInitializing: () => isInitializing,
    queueLength: () => queue.length,
  };
})();
