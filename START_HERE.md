# Start here
Extract the contents of this kit directly into `.` (not a nested folder). Preserve existing project files; if AGENTS.md already exists, reconcile before overwriting. Open CMD and run:

```cmd
cd /d "path\to\liquid_clipboard"
codex
```

Paste this bootstrap into Codex (or use `claude` instead, one agent at a time):

> Bạn là Lead Desktop Engineer kiêm QA Engineer của dự án Liquid Clipboard. Hãy đọc AGENTS.md, PROJECT_SPEC.md, hai ảnh trong references/ và các prompt trong prompts/. Bắt đầu stage 00 hoặc resume từ docs/STATE.json nếu đã có. Thực hiện trực tiếp trong thư mục dự án hiện tại, ở chế độ AUTO: tự triển khai từng stage theo thứ tự, tự chạy các kiểm thử thật, sửa lỗi và chỉ chuyển stage khi gate PASS có bằng chứng. Cập nhật checkpoint sau mỗi bước quan trọng, không đợi đến cuối stage. Không chỉ trả lời kế hoạch; hãy tạo/sửa code và chạy công cụ. Không tự bỏ qua test, không giả lập kết quả, không đụng dữ liệu thật ngoài dự án, không bypass quyền. Nếu có blocker thực sự hoặc cần tôi kiểm tra GUI, dừng và đưa đúng hướng dẫn cần thiết. Khi hết phiên/token, để lại trạng thái đủ để agent khác tiếp tục. Bắt đầu ngay.

For a single-stage run, say `SINGLE: thực hiện stage chưa hoàn thành đầu tiên theo AGENTS.md; dừng sau gate và cập nhật checkpoint`. For a new session use prompts/RESUME.md. Do not simultaneously let Claude and Codex edit this repo. The kit contains requirements and staged prompts, not finished software. No Figma MCP required.
