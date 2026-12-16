# Kế hoạch Thiết kế & Triển khai: Sổ Ghi Chép Bằng Giọng Nói (Voice Notes PWA)

## 1. Tổng quan Kiến trúc (Local-First, 100% Offline)

Ứng dụng **Voice Notes PWA** được thiết kế theo mô hình **Local-First**, chạy hoàn toàn trên trình duyệt (Mobile, Tablet, Desktop) mà không cần backend server. Toàn bộ dữ liệu ghi chú, mô hình AI nhận dạng giọng nói và tài nguyên giao diện đều được lưu trữ cục bộ trên thiết bị.

### Ngăn xếp công nghệ (Tech Stack)
- **Core Logic & State:** Rust biên dịch sang WebAssembly (`wasm32-unknown-unknown`) thông qua `wasm-bindgen`, `web-sys`, `js-sys`, `serde`, `serde_json`, `chrono`.
- **Build Tool:** `trunk` (đóng gói HTML/CSS/JS/WASM, tối ưu asset và hỗ trợ `--public-url` cho GitHub Pages).
- **Offline Speech-to-Text (STT):** `whisper.cpp` biên dịch sang WebAssembly (`whisper.wasm`) chạy trong **Web Worker** (`js/worker.js`) để tách biệt luồng tính toán AI khỏi UI thread.
  - **Model:** `ggml-tiny-q5_1.bin` (hoặc `ggml-tiny.bin`) đa ngôn ngữ, tối ưu dung lượng và tốc độ cho tiếng Việt (`language: "vi"`).
  - **Model Caching:** Lần đầu mở ứng dụng, tải model từ HuggingFace kèm thanh tiến trình (%) và lưu vĩnh viễn vào **IndexedDB** (kết hợp Cache API) để sử dụng hoàn toàn offline ở các lần sau.
- **Xử lý Âm thanh & VAD:**
  - Thu âm micro qua **Web Audio API** (`AudioContext` + `AudioWorklet` / `ScriptProcessor` fallback).
  - Resample chuẩn **16,000Hz Mono `Float32Array`** cho Whisper.
  - **VAD (Voice Activity Detection):** Theo dõi năng lượng RMS và ngưỡng im lặng; tự động ngắt câu khi người dùng ngừng nói khoảng **1.2 – 1.5 giây** để gửi đoạn audio sang Worker dịch ngay lập tức, đồng thời tạm nghỉ xử lý khi im lặng kéo dài để tiết kiệm pin.
- **Lưu trữ cục bộ:** Tự động lưu danh sách ghi chú và nội dung vào `localStorage` ngay khi có thay đổi (debounce nhẹ hoặc lưu tức thì).
- **PWA & Deploy:** `manifest.json`, Service Worker `sw.js` (chiến lược Cache-First), và GitHub Actions `.github/workflows/deploy.yml` tự động build & deploy lên nhánh `gh-pages`.

---

## 2. Cấu trúc Thư mục Dự án

```text
/
├── .github/
│   └── workflows/
│       └── deploy.yml          # CI/CD build Rust WASM + deploy gh-pages (Phase 4)
├── .gitignore                  # Chặn /target, /dist, *.bin, *.onnx, *.gguf
├── Cargo.toml                  # Rust dependencies & release profile tối ưu kích thước WASM
├── Trunk.toml                  # Cấu hình Trunk build
├── PLAN.md                     # Tài liệu thiết kế này
├── index.html                  # Khung HTML5 Minimalist Glassmorphism 3D + PWA meta
├── styles/
│   └── main.css                # Hệ thống CSS3 Glassmorphism 3D (Light & Dark Glass)
├── js/
│   ├── audio.js                # Web Audio API, VAD, Resample 16kHz, Wake Lock (Phase 2)
│   └── worker.js               # Web Worker chạy whisper.wasm & cache model IndexedDB (Phase 3)
├── manifest.json               # Web App Manifest cho Add to Home Screen (Phase 4)
├── sw.js                       # Service Worker Cache-First chạy offline 100% (Phase 4)
└── src/
    ├── lib.rs                  # Entry point wasm-bindgen, khởi tạo app & gắn event handlers
    ├── models.rs               # Struct Note, AppState, ThemeMode, StatusState
    ├── storage.rs              # Đọc/ghi ghi chú với localStorage
    ├── export.rs               # Xuất file .md, .doc (Word-compatible HTML/MIME) & Copy/Share
    └── commands.rs             # Bộ xử lý lệnh giọng nói tiếng Việt (Phase 3)
```

---

## 3. Thiết kế Giao diện: Minimalist Glassmorphism 3D

- **Bảng màu & Chất liệu kính:**
  - **Light Glass (Mặc định):** Nền mesh gradient trắng ngọc trai (`#f8fafc`) pha xanh sương mù nhạt (`#e0f2fe`, `#eef2ff`). Thẻ kính `rgba(255, 255, 255, 0.65)`, `backdrop-filter: blur(16px)`, viền sáng `1px solid rgba(255, 255, 255, 0.85)`, đổ bóng đa lớp tạo chiều sâu 3D nhẹ nhàng.
  - **Dark Glass:** Nền mesh gradient xanh đen sâu (`#0b1120`, `#172554`, `#1e1b4b`). Thẻ kính `rgba(15, 23, 42, 0.65)`, viền `1px solid rgba(255, 255, 255, 0.14)`.
- **Typography:** Font `Inter` / `Plus Jakarta Sans` (kèm system font stack hỗ trợ tiếng Việt sắc nét khi offline), cỡ chữ vùng soạn thảo `17.5px`, `line-height: 1.7`.
- **Bố cục 3 vùng tối giản (One-handed friendly):**
  1. **Top Glass Bar:**
     - Nút mở **Ngăn kéo danh sách ghi chú** (Notes Drawer).
     - Ô nhập **Tiêu đề ghi chú** (mặc định theo ngày giờ hiện tại, cho phép sửa trực tiếp).
     - **Đèn báo trạng thái** nhỏ gọn (Sẵn sàng offline / Đang tải model / Đang nghe).
     - Nút chuyển đổi nhanh **Light / Dark Glass**.
  2. **Vùng giữa (Trang giấy kính ~75% màn hình):**
     - `<textarea>` trong suốt trên nền kính nổi 3D, hỗ trợ chạm/gõ sửa trực tiếp mọi lúc.
     - Tự động chèn văn bản nhận dạng tại vị trí con trỏ (hoặc cuối văn bản) và cuộn mượt xuống dưới.
  3. **Floating Glass Dock (Thanh điều khiển nổi dưới đáy):**
     - **Trái:** Nút **Sao chép / Chia sẻ nhanh** (ưu tiên `navigator.share` trên mobile; fallback `navigator.clipboard.writeText` + toast thông báo trên desktop).
     - **Chính giữa:** Nút **Mic tròn 3D** nổi khối; khi ghi âm phát hào quang và co giãn nhịp nhàng theo cường độ âm thanh thực tế (`--mic-scale`, `--mic-glow`).
     - **Phải:** Nút **Xuất file** mở popover chọn tải về `.md` (Markdown) hoặc `.doc` (tương thích Microsoft Word).

---

## 4. Lộ trình Thực hiện Từng Phase

### Phase 1: Khung Rust + Trunk, Giao diện Glassmorphism 3D & Quản lý Ghi chú
- Khởi tạo `.gitignore`, `Cargo.toml`, `Trunk.toml`.
- Xây dựng kiến trúc Rust/WASM (`src/models.rs`, `src/storage.rs`, `src/export.rs`, `src/lib.rs`) quản lý danh sách nhiều ghi chú, tạo/chọn/xóa/sửa tiêu đề và nội dung, tự động lưu `localStorage`.
- Thiết kế hoàn chỉnh `index.html` và `styles/main.css` theo phong cách Minimalist Glassmorphism 3D (Light & Dark Glass), responsive 1 tay trên điện thoại và cửa sổ desktop, ngăn kéo danh sách ghi chú, toast thông báo, popover xuất `.md` / `.doc`, nút Copy/Share.
- **Kiểm tra:** Kiểm tra code Rust & build `trunk build` không lỗi.

### Phase 2: Thu âm Web Audio API, Sóng âm Mic 3D, Wake Lock & VAD 16kHz
- Tạo `js/audio.js` thu âm micro qua Web Audio API.
- Tính toán mức âm lượng thời gian thực (RMS) đẩy ra UI để nút Mic 3D co giãn & phát sáng theo giọng nói.
- Tích hợp **Screen Wake Lock API** giữ màn hình luôn sáng khi ghi âm và tự giải phóng khi dừng.
- Cài đặt thuật toán **VAD** (ngắt câu sau ~1.2–1.5s im lặng) và bộ **Resampler** về chuẩn `16,000Hz Mono Float32Array`.
- Kết nối cầu nối JS <-> Rust WASM cho nút Mic và trạng thái "Đang nghe".
- **Kiểm tra:** Build không lỗi, kiểm tra luồng thu âm/VAD/Wake Lock.

### Phase 3: Tích hợp `whisper.wasm` trong Web Worker & Lệnh Giọng Nói Tiếng Việt
- Tạo `js/worker.js` nạp `whisper.wasm` chạy nền.
- Tải model đa ngôn ngữ (`ggml-tiny-q5_1.bin`) từ HuggingFace lần đầu, hiển thị thanh tiến trình `%` trên giao diện và lưu vĩnh viễn vào IndexedDB / Cache API.
- Nối luồng audio chunk 16kHz từ VAD -> Worker -> nhận text tiếng Việt (`language: 'vi'`).
- Viết module `src/commands.rs` bằng Rust để chuyển đổi lệnh dấu câu tiếng Việt (*"xuống dòng"*, *"chấm"*, *"phẩy"*, *"gạch đầu dòng"*, *"chấm hỏi"*, *"chấm than"*...) và chèn mượt vào vị trí con trỏ trong trang giấy kính.
- **Kiểm tra:** Build release không lỗi, kiểm tra luồng STT & chèn văn bản.

### Phase 4: Hoàn thiện PWA Offline 100% & GitHub Actions Auto-Deploy
- Tạo `manifest.json` và bộ icon PWA.
- Tạo `sw.js` (Service Worker chiến lược Cache-First) và đăng ký trong `index.html` để cài đặt lên màn hình chính & chạy khi bật Chế độ máy bay.
- Tạo `.github/workflows/deploy.yml` tự động cài `trunk`, build `wasm32-unknown-unknown` release với `--public-url` khớp tên repo GitHub, và deploy lên `gh-pages`.
- **Kiểm tra:** Build release cuối cùng không lỗi, rà soát toàn bộ checklist.
