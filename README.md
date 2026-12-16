# Sổ Ghi Chép Bằng Giọng Nói (Voice Notes PWA)

Ứng dụng ghi chú bằng giọng nói tiếng Việt chạy **100% offline** trên trình duyệt (Điện thoại, Tablet, Máy tính), xây dựng bằng **Rust + WebAssembly** và **Whisper.cpp WASM**, giao diện **Minimalist Glassmorphism 3D**.

## Tính năng chính
- **Local-First & Offline 100%:** Không backend server. Toàn bộ ghi chú lưu trong `localStorage`, model AI (`ggml-tiny-q5_1.bin` ~32MB hoặc `ggml-base-q5_1.bin` ~60MB) tải 1 lần đầu và lưu vĩnh viễn trong **IndexedDB**.
- **Nhận dạng giọng nói tiếng Việt mượt mà:** Chạy `whisper.wasm` trong Web Worker kết hợp bộ cắt câu tự động **VAD (16kHz Mono)** và hiệu ứng nút Mic 3D co giãn theo giọng nói.
- **Lệnh giọng nói tiếng Việt:** Hỗ trợ *"xuống dòng"*, *"đoạn mới"*, *"gạch đầu dòng"*, *"dấu chấm"*, *"dấu phẩy"*, *"dấu chấm hỏi"*, *"dấu chấm than"* và tự động viết hoa đầu câu.
- **Xuất & Chia sẻ nhanh:** Chia sẻ trực tiếp trên mobile (`Web Share API`), sao chép clipboard trên PC, hoặc tải về file `.doc` (Microsoft Word) và `.md` (Markdown).
- **Light & Dark Glass:** Giao diện kính mờ nổi khối 3D, hỗ trợ Screen Wake Lock giữ sáng màn hình khi ghi âm.

---

## Triển khai tự động lên GitHub Pages

1. Đẩy mã nguồn lên nhánh `main` (hoặc `master`) của repository GitHub của bạn.
2. GitHub Actions ([`.github/workflows/deploy.yml`](.github/workflows/deploy.yml)) sẽ tự động biên dịch `trunk build --release --public-url "/<tên-repo>/"` và đẩy thư mục `dist/` lên nhánh `gh-pages`.
3. Vào **Settings → Pages** trên GitHub, chọn **Deploy from a branch** → nhánh **`gh-pages`** (`/ (root)`) → **Save**.

---

## Cài đặt PWA lên Màn hình chính (Dùng khi bật Chế độ máy bay)

- **iPhone / iPad (Safari):**
  1. Mở link GitHub Pages bằng trình duyệt **Safari**.
  2. Chờ thanh tiến trình tải model AI đạt 100% ở lần mở đầu tiên.
  3. Nhấn nút **Chia sẻ (Share)** ở thanh dưới → chọn **Thêm vào MH chính (Add to Home Screen)**.
- **Android (Chrome / Edge):**
  1. Mở trang web trên Chrome → chờ tải model AI xong.
  2. Nhấn menu `⋮` → chọn **Cài đặt ứng dụng (Install app)** hoặc **Thêm vào màn hình chính**.
- **Máy tính (Chrome / Edge):**
  1. Nhấn biểu tượng **Cài đặt (Install)** ở góc phải thanh địa chỉ để chạy như ứng dụng desktop độc lập.

---

## Phát triển & Build cục bộ

```bash
# Cài target wasm32 và trunk (nếu chưa có)
rustup target add wasm32-unknown-unknown
cargo install trunk --locked

# Chạy dev server
trunk serve --open

# Build bản release
trunk build --release
```
