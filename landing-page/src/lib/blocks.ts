// Copy for the "what it does" blocks — short, plain, human-readable copy
// that non-technical visitors can scan quickly, in English and Vietnamese.

import type { Lang } from "./i18n";

export type BlockId =
  "capture" | "inbox" | "runbooks" | "focus" | "palette" | "details" | "undo" | "ai" | "keys";

export interface Block {
  id: BlockId;
  title: string;
  fact: string;
}

export const BLOCKS: Block[] = [
  {
    id: "runbooks",
    title: "Project notes & runbooks",
    fact: "Floating docs per project. Filter by category, paste screenshots inline, and copy auto-formatted shell commands in one click.",
  },
  {
    id: "capture",
    title: "Capture in a second",
    fact: "One shortcut over any app. Type, hit Enter, back to work.",
  },
  {
    id: "inbox",
    title: "Group & find fast",
    fact: "Organize by project or day. Type any word to find it.",
  },
  {
    id: "focus",
    title: "Floating Focus pill",
    fact: "Press F on any note to keep it quietly in view with step progress and one-click done.",
  },
  {
    id: "palette",
    title: "Command Palette",
    fact: "Press ⌘K in the inbox to jump to any view, project, look, or action in a few keystrokes.",
  },
  {
    id: "details",
    title: "Steps, details & files",
    fact: "Break notes into steps, add notes, and attach files. Saved as you type.",
  },
  {
    id: "undo",
    title: "30-day Trash",
    fact: "Deleted notes wait 30 days in Trash so you can restore anytime.",
  },
  {
    id: "ai",
    title: "Optional AI polish",
    fact: "Turn rough notes into clear sentences, only when you click.",
  },
  {
    id: "keys",
    title: "Built for your keyboard",
    fact: "Every action has a shortcut. Press ? anytime to see them all.",
  },
];

export const BLOCKS_BY_LANG: Record<Lang, Block[]> = {
  en: BLOCKS,
  vi: [
    {
      id: "runbooks",
      title: "Ghi chú dự án & runbook",
      fact: "Cửa sổ nổi riêng theo dự án. Lọc danh mục, dán ảnh trực tiếp và sao chép lệnh shell tự định dạng trong một chạm.",
    },
    {
      id: "capture",
      title: "Ghi nhanh trong tích tắc",
      fact: "Một phím tắt trên mọi ứng dụng. Gõ, nhấn Enter, quay lại việc.",
    },
    {
      id: "inbox",
      title: "Nhóm & tìm cực nhanh",
      fact: "Nhóm theo dự án hoặc ngày. Gõ vài chữ là thấy ngay.",
    },
    {
      id: "focus",
      title: "Thanh Tập trung nổi",
      fact: "Nhấn F ở bất kỳ ghi chú nào để ghim lên màn hình, kèm tiến độ bước và đánh dấu xong một chạm.",
    },
    {
      id: "palette",
      title: "Bảng lệnh nhanh",
      fact: "Nhấn ⌘K trong hộp thư để nhảy tới mọi mục, dự án, giao diện hoặc thao tác chỉ bằng vài phím.",
    },
    {
      id: "details",
      title: "Các bước, chi tiết & tệp",
      fact: "Chia nhỏ các bước, viết mô tả và đính kèm tệp. Tự lưu khi gõ.",
    },
    {
      id: "undo",
      title: "Thùng rác 30 ngày",
      fact: "Ghi chú đã xóa giữ 30 ngày trong Thùng rác để khôi phục bất cứ lúc nào.",
    },
    {
      id: "ai",
      title: "AI chỉnh câu chữ",
      fact: "Biến ghi chú vội thành câu rõ ràng. Tùy chọn, chỉ chạy khi bấm.",
    },
    {
      id: "keys",
      title: "Làm mọi thứ bằng phím",
      fact: "Mọi thao tác đều có phím tắt. Nhấn ? để xem toàn bộ.",
    },
  ],
};
