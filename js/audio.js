/**
 * Phase 2: Web Audio API Mic Capture, Screen Wake Lock,
 * Real-time 3D Mic Visualizer (--mic-level), and 16kHz Playback Tester.
 */
(function () {
  let audioCtx = null;
  let mediaStream = null;
  let sourceNode = null;
  let analyserNode = null;
  let processorNode = null;
  let silentGain = null;
  let wakeLock = null;
  let rafId = null;
  let isRecording = false;
  let currentLevel = 0;

  let activePlaySource = null;
  let playCtx = null;

  function setMicLevelCss(level) {
    const clamped = Math.max(0, Math.min(1, level));
    const micBtn = document.getElementById("mic-btn");
    const micSlot = document.querySelector(".mic-slot");
    if (micBtn) micBtn.style.setProperty("--mic-level", clamped.toFixed(3));
    if (micSlot) micSlot.style.setProperty("--mic-level", clamped.toFixed(3));
  }

  async function requestWakeLock() {
    if (!("wakeLock" in navigator) || !isRecording) return;
    try {
      wakeLock = await navigator.wakeLock.request("screen");
      wakeLock.addEventListener("release", () => {
        wakeLock = null;
      });
    } catch (_) {
      // Wake Lock may be denied on low battery or unsupported browsers
    }
  }

  async function releaseWakeLock() {
    if (wakeLock) {
      try {
        await wakeLock.release();
      } catch (_) {}
      wakeLock = null;
    }
  }

  function handleVisibilityChange() {
    if (document.visibilityState === "hidden") {
      releaseWakeLock();
    } else if (document.visibilityState === "visible" && isRecording) {
      requestWakeLock();
    }
  }

  function mapMicError(err) {
    const name = err && err.name ? err.name : "";
    if (name === "NotAllowedError" || name === "PermissionDeniedError") {
      return "Bạn đã từ chối quyền Micro. Hãy cấp quyền trong cài đặt trình duyệt.";
    }
    if (name === "NotFoundError" || name === "DevicesNotFoundError") {
      return "Không tìm thấy thiết bị Micro trên máy.";
    }
    if (name === "NotReadableError" || name === "TrackStartError") {
      return "Micro đang được ứng dụng khác sử dụng.";
    }
    if (name === "SecurityError") {
      return "Trình duyệt yêu cầu kết nối HTTPS để dùng Micro.";
    }
    return "Không thể bật Micro: " + (err && err.message ? err.message : "Lỗi không xác định");
  }

  function startVisualizerLoop() {
    if (!analyserNode) return;
    const buf = new Float32Array(analyserNode.fftSize);

    function tick() {
      if (!isRecording || !analyserNode) return;
      analyserNode.getFloatTimeDomainData(buf);
      let sum = 0;
      for (let i = 0; i < buf.length; i++) {
        sum += buf[i] * buf[i];
      }
      const rms = Math.sqrt(sum / buf.length);
      // Map speech RMS (~0.005..0.20) to 0.0..1.0 with smooth decay
      const target = Math.min(1, Math.max(0, (rms - 0.004) / 0.14));
      currentLevel = target > currentLevel
        ? currentLevel * 0.45 + target * 0.55
        : currentLevel * 0.82 + target * 0.18;

      setMicLevelCss(currentLevel);
      rafId = requestAnimationFrame(tick);
    }

    rafId = requestAnimationFrame(tick);
  }

  async function start(callbacks) {
    if (isRecording) return;

    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
      callbacks.onError("Trình duyệt không hỗ trợ thu âm (hoặc thiếu HTTPS).");
      return;
    }

    try {
      mediaStream = await navigator.mediaDevices.getUserMedia({
        audio: {
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
          channelCount: 1,
        },
        video: false,
      });
    } catch (err) {
      callbacks.onError(mapMicError(err));
      return;
    }

    try {
      const AudioContextCtor = window.AudioContext || window.webkitAudioContext;
      audioCtx = new AudioContextCtor();
      if (audioCtx.state === "suspended") {
        await audioCtx.resume();
      }

      isRecording = true;
      document.addEventListener("visibilitychange", handleVisibilityChange);
      await requestWakeLock();

      sourceNode = audioCtx.createMediaStreamSource(mediaStream);
      analyserNode = audioCtx.createAnalyser();
      analyserNode.fftSize = 1024;
      analyserNode.smoothingTimeConstant = 0.7;

      // 4096 samples (~85ms at 48kHz) — low overhead for mobile battery
      processorNode = audioCtx.createScriptProcessor(4096, 1, 1);
      silentGain = audioCtx.createGain();
      silentGain.gain.value = 0;

      callbacks.onInitSampleRate(audioCtx.sampleRate);

      processorNode.onaudioprocess = (event) => {
        if (!isRecording) return;
        const input = event.inputBuffer.getChannelData(0);
        callbacks.onAudioFrame(input);
      };

      sourceNode.connect(analyserNode);
      analyserNode.connect(processorNode);
      processorNode.connect(silentGain);
      silentGain.connect(audioCtx.destination);

      startVisualizerLoop();
      callbacks.onStarted();
    } catch (err) {
      await stop(null);
      callbacks.onError("Lỗi khởi tạo bộ xử lý âm thanh: " + (err && err.message ? err.message : err));
    }
  }

  async function stop(onFlush) {
    isRecording = false;
    document.removeEventListener("visibilitychange", handleVisibilityChange);

    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
    currentLevel = 0;
    setMicLevelCss(0);

    if (processorNode) {
      processorNode.onaudioprocess = null;
      try { processorNode.disconnect(); } catch (_) {}
      processorNode = null;
    }
    if (analyserNode) {
      try { analyserNode.disconnect(); } catch (_) {}
      analyserNode = null;
    }
    if (sourceNode) {
      try { sourceNode.disconnect(); } catch (_) {}
      sourceNode = null;
    }
    if (silentGain) {
      try { silentGain.disconnect(); } catch (_) {}
      silentGain = null;
    }
    if (mediaStream) {
      mediaStream.getTracks().forEach((t) => t.stop());
      mediaStream = null;
    }
    if (audioCtx) {
      try { await audioCtx.close(); } catch (_) {}
      audioCtx = null;
    }

    await releaseWakeLock();

    if (typeof onFlush === "function") {
      onFlush();
    }
  }

  function play16kChunk(float32Data, onEnded) {
    stopPlayback();
    if (!float32Data || float32Data.length === 0) {
      if (onEnded) onEnded();
      return;
    }

    const AudioContextCtor = window.AudioContext || window.webkitAudioContext;
    if (!playCtx || playCtx.state === "closed") {
      playCtx = new AudioContextCtor();
    }
    if (playCtx.state === "suspended") {
      playCtx.resume();
    }

    const buffer = playCtx.createBuffer(1, float32Data.length, 16000);
    buffer.getChannelData(0).set(float32Data);

    const src = playCtx.createBufferSource();
    src.buffer = buffer;
    src.connect(playCtx.destination);
    src.onended = () => {
      if (activePlaySource === src) {
        activePlaySource = null;
      }
      if (onEnded) onEnded();
    };
    activePlaySource = src;
    src.start();
  }

  function stopPlayback() {
    if (activePlaySource) {
      try {
        activePlaySource.stop();
      } catch (_) {}
      activePlaySource = null;
    }
  }

  window.voiceAudio = {
    start,
    stop,
    play16kChunk,
    stopPlayback,
    isRecording: () => isRecording,
  };
})();
