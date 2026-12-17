//! Bilingual category symbols and swatches. Keys are persisted in user settings.
//! The first group supplies the 8 × 2 quick picker. The other groups are searchable.

use crate::i18n::{ResolvedLang, tr_r};
use eframe::egui::Color32;

#[derive(Clone, Copy, Debug)]
pub struct CatIconDef {
    pub key: &'static str,
    pub label_zh: &'static str,
    pub label_en: &'static str,
    pub keywords_zh: &'static str,
    pub keywords_en: &'static str,
    pub path_d: &'static str,
    pub group: usize,
}

impl CatIconDef {
    pub fn label(self, lang: ResolvedLang) -> &'static str {
        tr_r(lang, self.label_zh, self.label_en)
    }

    pub fn matches_query(self, q_lower: &str) -> bool {
        self.label_zh.to_lowercase().contains(q_lower)
            || self.label_en.to_lowercase().contains(q_lower)
            || self.keywords_zh.to_lowercase().contains(q_lower)
            || self.keywords_en.to_lowercase().contains(q_lower)
            || self.key.contains(q_lower)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CatColorDef {
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub light: [u8; 3],
    pub dark: [u8; 3],
}

impl CatColorDef {
    pub fn color(self, is_dark: bool) -> Color32 {
        let [r, g, b] = if is_dark { self.dark } else { self.light };
        Color32::from_rgb(r, g, b)
    }

    pub fn hex(self, is_dark: bool) -> String {
        let [r, g, b] = if is_dark { self.dark } else { self.light };
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    pub fn label(self, lang: ResolvedLang) -> &'static str {
        tr_r(lang, self.name_zh, self.name_en)
    }
}

pub const ICON_GROUPS_ZH: [&str; 5] = ["常用", "阅读", "办公", "标记", "生活"];
pub const ICON_GROUPS_EN: [&str; 5] = ["Common", "Reading", "Office", "Status", "Life"];

pub fn icon_group_label(group: usize, lang: ResolvedLang) -> &'static str {
    match lang {
        ResolvedLang::ZhCn => ICON_GROUPS_ZH.get(group).copied().unwrap_or("常用"),
        ResolvedLang::EnUs => ICON_GROUPS_EN.get(group).copied().unwrap_or("Common"),
    }
}

pub const ICONS: [CatIconDef; 80] = [
    // 常用 / Common
    CatIconDef { key: "folder", label_zh: "文件夹", label_en: "Folder", keywords_zh: "分类 目录 资料", keywords_en: "category directory files", path_d: "M2.85 8.25c0-3.11 1.4-4.61 4.38-4.61h1.28c1.48 0 2.12.51 2.87 1.52l.19.25c.73 1 1.47 1.37 2.8 1.37h2.32q4.46 0 4.46 4.52v4.43q0 4.57-4.54 4.57H7.39q-4.54 0-4.54-4.57Z", group: 0 },
    CatIconDef { key: "star", label_zh: "星标", label_en: "Star", keywords_zh: "重点 收藏 喜欢", keywords_en: "important favorite highlight", path_d: "M10.7 3.6q1.3-2.65 2.6 0l1.99 4.13q.26.55.95.64l4.25.61q2.35.37.65 2.15l-2.94 3.19q-.57.54-.43 1.32l.8 4.23q.47 2.53-1.84 1.31l-4.04-2.13q-.69-.38-1.38 0l-4.04 2.13q-2.31 1.22-1.84-1.31l.8-4.23q.14-.78-.43-1.32l-2.94-3.19Q1.25 9.35 3.6 8.98l4.16-.61q.69-.09.95-.64Z", group: 0 },
    CatIconDef { key: "heart", label_zh: "喜欢", label_en: "Favorites", keywords_zh: "爱心 收藏 生活", keywords_en: "heart love life", path_d: "M12 20.85C10.65 20.85 2.4 14 2.4 9.03c0-5.6 6.3-7.73 9.6-3.07 3.3-4.66 9.6-2.53 9.6 3.07 0 4.97-8.25 11.82-9.6 11.82Z", group: 0 },
    CatIconDef { key: "tagbook", label_zh: "书签", label_en: "Bookmark", keywords_zh: "标记 收藏 阅读", keywords_en: "saved favorites reading", path_d: "M4.95 6.55q0-3.6 3.6-3.6h6.9q3.6 0 3.6 3.6v13.13c0 1.2-1 1.65-2.05.98l-4-2.56q-1-.64-2 0l-4 2.56c-1.05.67-2.05.22-2.05-.98Z", group: 0 },
    CatIconDef { key: "flag", label_zh: "重点", label_en: "Flag", keywords_zh: "计划 目标 旗帜 重点 里程碑 要紧", keywords_en: "Plan flag milestone priority", path_d: "M4.5 21.5V4.8c5.1-5.25 10.2 3.5 15-1.12v10.18c-4.8 4.62-9.9-4.13-15 1.12", group: 0 },
    CatIconDef { key: "tag", label_zh: "标签", label_en: "Tag", keywords_zh: "标记 分类 专题", keywords_en: "label topic tag", path_d: "M3 6.93Q3 3 6.93 3H10.58Q12.6 3 14.01 4.41L19.72 10.12C21.79 12.19 21.79 14.02 19.72 16.09L16.09 19.72C14.02 21.79 12.19 21.79 10.12 19.72L4.41 14.01Q3 12.6 3 10.58ZM7.41 7.55H7.74", group: 0 },
    CatIconDef { key: "pinboard", label_zh: "置顶", label_en: "Pinned", keywords_zh: "固定 重要 图钉", keywords_en: "pinboard important tack", path_d: "M15.67 4.37C14.03 2.74 11.91 4.24 12.34 6.16C12.51 6.93 12.45 7.35 11.81 7.84L10.97 8.49C10.22 9.06 9.44 9.03 8.17 8.59C6.63 8.05 5.56 8.19 4.88 8.86C4.33 9.42 4.4 10.23 5.05 10.88L13.12 18.95C13.77 19.6 14.58 19.67 15.14 19.12C15.81 18.44 15.95 17.37 15.41 15.83C14.97 14.56 14.94 13.78 15.51 13.03L16.16 12.19C16.65 11.55 17.07 11.49 17.84 11.66C19.76 12.09 21.26 9.97 19.63 8.33ZM9.11 14.89L3.93 20.07", group: 0 },
    CatIconDef { key: "done", label_zh: "完成", label_en: "Done", keywords_zh: "成功 已办 结束 审批 已读 已完成", keywords_en: "complete approved finished check read", path_d: "M2.7 12a9.3 9.3 0 1 0 18.6 0 9.3 9.3 0 1 0-18.6 0ZM7.45 12.2l3.05 3.04 6.1-6.35", group: 0 },
    CatIconDef { key: "paper", label_zh: "文档", label_en: "Document", keywords_zh: "论文 文章 报告 文件 pdf", keywords_en: "paper article report pdf file", path_d: "M7.6 2.6h5.6c1.1 0 1.7.25 2.5 1.05l2.75 2.75c.75.75 1.05 1.5 1.05 2.55v9.35c0 2-1.1 3.1-3.1 3.1H7.6c-2 0-3.1-1.1-3.1-3.1V5.7c0-2 1.1-3.1 3.1-3.1ZM13.5 2.8v3.3c0 1.65.8 2.4 2.4 2.4h3.35M8.4 12.5h7.2M8.4 16.5h4.7", group: 0 },
    CatIconDef { key: "book", label_zh: "书籍", label_en: "Book", keywords_zh: "教材 书本 阅读 课本", keywords_en: "textbook reading manual handbook", path_d: "M12 6.45Q8.2 3.55 3.7 4.6q-1.4.32-1.4 1.81v11.55q0 1.35 1.35.99Q8.2 17.8 12 20.6q3.8-2.8 8.35-1.65 1.35.36 1.35-.99V6.41q0-1.49-1.4-1.81Q15.8 3.55 12 6.45Zm0 .1v13.8", group: 0 },
    CatIconDef { key: "note", label_zh: "笔记", label_en: "Notes", keywords_zh: "笔记本 记录 手账", keywords_en: "notebook journal memo", path_d: "M4.76 7.19C4.76 4.33 6.05 3.02 8.89 3.02H15.95C18.79 3.02 20.1 4.33 20.1 7.19V16.81C20.1 19.67 18.79 20.98 15.95 20.98H8.89C6.05 20.98 4.76 19.67 4.76 16.81ZM2.7 8.24H6.93M2.7 15.76H6.93M10.73 9.74H16.13M10.73 14.2H14.48", group: 0 },
    CatIconDef { key: "checklist", label_zh: "待办", label_en: "Tasks", keywords_zh: "清单 任务 事项 清单 待处理", keywords_en: "todo checklist list plan todo", path_d: "M3 6.6l2.05 2.05L8.65 5M12.4 7H21M3 16.8l2.05 2.05 3.6-3.65M12.4 17.1H21", group: 0 },
    CatIconDef { key: "clock", label_zh: "稍后", label_en: "Later", keywords_zh: "时间 时钟 最近 稍后阅读 稍后读 待读", keywords_en: "time clock recent read later read later", path_d: "M2.78 12a9.22 9.22 0 1 0 18.44 0a9.22 9.22 0 1 0 -18.44 0ZM12 12V6.55M12 12L15.897 14.25", group: 0 },
    CatIconDef { key: "case", label_zh: "工作", label_en: "Work", keywords_zh: "项目 公文包 商务", keywords_en: "project briefcase business office", path_d: "M5.55 6.95h12.9q3.15 0 3.15 3.15v7q0 3.15-3.15 3.15H5.55q-3.15 0-3.15-3.15v-7q0-3.15 3.15-3.15ZM8.5 6.8V5.5q0-2.15 2.15-2.15h2.7q2.15 0 2.15 2.15v1.3M2.5 11.5q9.5 4 19 0M12 13.9v1.9", group: 0 },
    CatIconDef { key: "cap", label_zh: "学业", label_en: "Study", keywords_zh: "学位 学生 毕业 学校 教育 课程", keywords_en: "education school university course thesis", path_d: "M2.9 8.45 11 4.3q1-.5 2 0l8.1 4.15q1.13.56 0 1.15L13 13.75q-1 .5-2 0L2.9 9.6q-1.13-.59 0-1.15ZM6 11.4v4.8c2.9 3.5 9.1 3.5 12 0v-4.8m3.2-2.3v6.6", group: 0 },
    CatIconDef { key: "box", label_zh: "归档", label_en: "Archive", keywords_zh: "存档 收纳 文件 资料", keywords_en: "archive box storage backup", path_d: "M4.3 4h15.4q2 0 2 2v1.6q0 1.9-2 1.9H4.3q-2 0-2-1.9V6q0-2 2-2ZM4.3 9.7v7.4q0 3.3 3.3 3.3h8.8q3.3 0 3.3-3.3V9.7M9.6 13.8h4.8", group: 0 },
    // 阅读 / Reading
    CatIconDef { key: "shelf", label_zh: "书架", label_en: "Library", keywords_zh: "图书 书籍 资料库", keywords_en: "bookshelf library collection", path_d: "M3.46 4V20M8.48 4V20M13.98 5.01L14.86 4.77C16.15 4.42 17.43 5.15 17.79 6.44L20.59 16.7C20.95 17.99 20.21 19.28 18.93 19.63L18.05 19.87C16.76 20.22 15.48 19.49 15.12 18.2L12.32 7.94C11.96 6.65 12.7 5.36 13.98 5.01ZM13.08 10.08L18.22 8.67", group: 1 },
    CatIconDef { key: "journal", label_zh: "期刊", label_en: "Journal", keywords_zh: "杂志 新闻 文献 论文", keywords_en: "magazine news paper journal", path_d: "M3.14 7.44C3.14 4.54 4.4 3.29 7.25 3.29L12.33 3.29C15.2 3.29 16.44 4.54 16.44 7.44L16.44 17.68C16.44 19.37 17.29 20.43 18.68 20.43C20.06 20.43 20.91 19.37 20.91 17.68L20.91 9.78Q20.91 7.16 18.32 7.16L16.44 7.16M18.68 20.43L7.25 20.43C4.4 20.43 3.14 19.17 3.14 16.29L3.14 7.44M6.81 7.97L12.78 7.97M6.81 11.96L12.78 11.96M6.81 15.95L10.4 15.95", group: 1 },
    CatIconDef { key: "quote", label_zh: "引文", label_en: "Quotes", keywords_zh: "引用 摘录 文献 参考", keywords_en: "citation excerpt reference", path_d: "M9.56 5.5C5.67 6.66 3 10.32 3 14.91v1.99q0 2.09 2.09 2.09h2.78q2.08 0 2.08-2.09v-3.03q0-2.08-2.08-2.08H6.66c.27-1.15 1.21-2.55 2.9-3.45ZM20.54 5.5C16.65 6.66 14 10.32 14 14.91v1.99q0 2.09 2.09 2.09h2.78q2.08 0 2.08-2.09v-3.03q0-2.08-2.08-2.08h-1.21c.27-1.15 1.21-2.55 2.88-3.45Z", group: 1 },
    CatIconDef { key: "write", label_zh: "写作", label_en: "Writing", keywords_zh: "钢笔 创作 论文", keywords_en: "pen author essay writing", path_d: "M4.68 14.65L15.33 4C16.84 2.49 18.67 2.5 20.03 3.86C21.39 5.22 21.4 7.05 19.89 8.56L9.24 19.21C8.52 19.93 7.86 20.21 6.89 20.4L4.77 20.81C3.54 21.05 2.84 20.35 3.08 19.12L3.49 17C3.68 16.03 3.96 15.37 4.68 14.65ZM13.56 5.77L18.12 10.33", group: 1 },
    CatIconDef { key: "mark", label_zh: "标注", label_en: "Markup", keywords_zh: "高亮 荧光笔 标记", keywords_en: "highlight highlighter annotate", path_d: "M4.68 14.65L15.33 4C16.84 2.49 18.67 2.5 20.03 3.86C21.39 5.22 21.4 7.05 19.89 8.56L9.24 19.21C8.52 19.93 7.86 20.21 6.89 20.4L4.77 20.81C3.54 21.05 2.84 20.35 3.08 19.12L3.49 17C3.68 16.03 3.96 15.37 4.68 14.65ZM13.56 5.77L18.12 10.33M13.72 20.35H20.81", group: 1 },
    CatIconDef { key: "translate", label_zh: "翻译", label_en: "Language", keywords_zh: "语言 英语 外文", keywords_en: "translate foreign english", path_d: "M2.6 6h11.8M8.5 2.5V6m3.3.25Q11.1 14 3 18.5M5.6 9q1.1 3.2 4.6 5.6m1.9 6.3 4.3-10.8q.49-1.16.98 0l4.3 10.8M13.8 17h6.1", group: 1 },
    CatIconDef { key: "list", label_zh: "大纲", label_en: "Outline", keywords_zh: "提纲 章节 目录 索引", keywords_en: "toc index chapters list", path_d: "M3.4 5.1h17.2M3.4 12h.25m4.2 0h12.7M3.4 18.9h.25m4.2 0h8.4", group: 1 },
    CatIconDef { key: "stack", label_zh: "资料", label_en: "Docs", keywords_zh: "文稿 文件 原文 论文", keywords_en: "papers files stack documents", path_d: "M3 15.8V6.3Q3 3 6.3 3h9.5M10.5 7h7.1q3.4 0 3.4 3.4v7.2q0 3.4-3.4 3.4h-7.1q-3.4 0-3.4-3.4v-7.2Q7.1 7 10.5 7ZM11 11.6h6m-6 4.6h4.1", group: 1 },
    CatIconDef { key: "attach", label_zh: "附件", label_en: "Attach", keywords_zh: "材料 链接 曲别针", keywords_en: "attachment paperclip appendix", path_d: "M12.68 2.84L4.4 11.41C2.23 13.66 2.29 17.24 4.54 19.41C6.79 21.58 10.37 21.52 12.54 19.27L20.59 10.93C22.04 9.43 21.99 7.05 20.5 5.6C19 4.15 16.61 4.19 15.17 5.69L7.11 14.03C6.39 14.78 6.41 15.98 7.16 16.7C7.91 17.42 9.1 17.4 9.82 16.65L16.66 9.57", group: 1 },
    CatIconDef { key: "image", label_zh: "图片", label_en: "Images", keywords_zh: "插图 素材 照片 图集", keywords_en: "figure photo picture gallery", path_d: "M5.65 4.05h12.7q3.25 0 3.25 3.25v9.4q0 3.25-3.25 3.25H5.65q-3.25 0-3.25-3.25V7.3q0-3.25 3.25-3.25ZM3.2 18.2l4-4q1.2-1.2 2.45 0l1.55 1.55 4.9-4.9q1.2-1.2 2.4 0l3 3M7 8.95a1 1 0 1 0 2 0 1 1 0 1 0-2 0Z", group: 1 },
    CatIconDef { key: "slides", label_zh: "课件", label_en: "Slides", keywords_zh: "演示 报告 ppt 课程", keywords_en: "presentation deck lecture ppt", path_d: "M2.3 4h19.4M4 4.3v8.8q0 3 3 3h10q3 0 3-3V4.3M12 16.1v4.6M8.9 21h6.2M8.4 11.9v-1.5M12 11.9V7.8m3.6 4.1V9.3", group: 1 },
    CatIconDef { key: "lib", label_zh: "学术", label_en: "Academy", keywords_zh: "学院 学校 图书馆 建筑", keywords_en: "academic institute college museum", path_d: "M2.9 7.38l8-4.22q1.1-.57 2.2 0l8 4.22q1.2.64.18 1.35H2.72q-1.02-.71.18-1.35ZM5.7 12.4v4.8m6.3-4.8v4.8m6.3-4.8v4.8M3 20.6h18", group: 1 },
    CatIconDef { key: "link", label_zh: "链接", label_en: "Links", keywords_zh: "网页 网址 参考 资源", keywords_en: "url web reference resource", path_d: "M10 6.9l2.4-2.4c4.8-4.8 11.9 2.3 7.1 7.1L17.1 14M14 17.1l-2.4 2.4C6.8 24.3-.3 17.2 4.5 12.4L6.9 10M8.9 15.1l6.2-6.2", group: 1 },
    CatIconDef { key: "draft", label_zh: "草稿", label_en: "Draft", keywords_zh: "初稿 编辑 铅笔 写作", keywords_en: "edit pencil manuscript", path_d: "M5 5.6q0-2.8 2.8-2.8h8.4q2.8 0 2.8 2.8v8.5c0 1.3-.3 1.8-1.2 2.7L14.6 20q-1.2 1.2-2.7 1.2H7.8q-2.8 0-2.8-2.8ZM12.7 21v-3.7q0-2.6 2.6-2.6h3.5M9 7.8h6M9 11.5h3.1", group: 1 },
    CatIconDef { key: "speech", label_zh: "批注", label_en: "Comments", keywords_zh: "评论 想法 阅读 讨论", keywords_en: "comment review discussion", path_d: "M2.6 11.45c0-5 4.1-8.3 9.4-8.3s9.4 3.3 9.4 8.3-4.1 8.3-9.4 8.3q-1.7 0-3.3-.42l-4.45 1.42q-1.2.36-.8-.92l1.06-3.27q-1.91-2.1-1.91-5.11ZM7.7 9.65h8.6m-8.6 3.8h5.4", group: 1 },
    CatIconDef { key: "bulb", label_zh: "灵感", label_en: "Ideas", keywords_zh: "想法 创意 灯泡", keywords_en: "idea creative tip thought", path_d: "M9 17c0-3.25-4-4.1-4-8.05a7 6.65 0 1 1 14 0C19 12.9 15 13.75 15 17ZM10 21h4", group: 1 },
    // 办公 / Office
    CatIconDef { key: "inbox", label_zh: "收件", label_en: "Inbox", keywords_zh: "邮件 信件 合同", keywords_en: "mail email contract inbox", path_d: "M2.6 12.7 5.3 6q.87-2.1 3.2-2.1h7q2.33 0 3.2 2.1l2.7 6.7q.3.8.3 1.65v2.55q0 3.2-3.2 3.2h-13q-3.2 0-3.2-3.2v-2.55q0-.85.3-1.65ZM2.7 13h4.35c2.25 0 1.6 3.05 4.95 3.05s2.7-3.05 4.95-3.05h4.35", group: 2 },
    CatIconDef { key: "calendar", label_zh: "日程", label_en: "Calendar", keywords_zh: "日历 计划 日期 会议", keywords_en: "schedule date meeting plan", path_d: "M6.35 5h11.3q3.25 0 3.25 3.25v9.6q0 3.25-3.25 3.25H6.35q-3.25 0-3.25-3.25v-9.6Q3.1 5 6.35 5ZM7.8 2.7v4.6m8.4-4.6v4.6M3.3 10.7h17.4M8.1 15.65h.35m3.6 0h.35", group: 2 },
    CatIconDef { key: "goal", label_zh: "目标", label_en: "Goal", keywords_zh: "任务 靶心 绩效", keywords_en: "target okr focus", path_d: "M21.25 11.25a9.3 9.3 0 1 1-8.5-8.5M17 12a5 5 0 1 1-5-5M12 12l5.8-5.8m.05 0V3.85L20 2.2V4h1.8l-1.65 2.2Z", group: 2 },
    CatIconDef { key: "team", label_zh: "团队", label_en: "Team", keywords_zh: "成员 人员 合作 部门", keywords_en: "people group collaboration", path_d: "M4.5 7.8a3.9 3.9 0 1 0 7.8 0 3.9 3.9 0 1 0-7.8 0ZM2.3 19.9q0-5.1 6.1-5.1t6.1 5.1M16 4.4c3.95.6 4.3 6.6 0 7.2m1.9 3.55q3.75.7 3.75 4.75", group: 2 },
    CatIconDef { key: "person", label_zh: "个人", label_en: "Personal", keywords_zh: "用户 我的 简历 证件", keywords_en: "user profile resume private", path_d: "M7.95 7.15a4.05 4.05 0 1 0 8.1 0 4.05 4.05 0 1 0-8.1 0ZM5 20.55c-1.48 0-1.16-5.96 7-5.96s8.48 5.96 7 5.96Z", group: 2 },
    CatIconDef { key: "prize", label_zh: "成果", label_en: "Awards", keywords_zh: "奖项 奖杯 竞赛 证书", keywords_en: "trophy award certificate", path_d: "M6.75 3.25h10.5v5.8a5.25 5.25 0 0 1-10.5 0ZM6.6 5.8H3.5q-1.3 0-1.1 1.2.47 5.25 5.05 5.25M17.4 5.8h3.1q1.3 0 1.1 1.2-.47 5.25-5.05 5.25M12 14.4V20M8 20.8h8", group: 2 },
    CatIconDef { key: "lock", label_zh: "私密", label_en: "Private", keywords_zh: "保密 锁定 安全 财务", keywords_en: "lock secure finance legal", path_d: "M7.7 10.1h8.6q3.4 0 3.4 3.4v4.15q0 3.4-3.4 3.4H7.7q-3.4 0-3.4-3.4V13.5q0-3.4 3.4-3.4ZM7.45 10V7.45a4.55 4.55 0 0 1 9.1 0V10M12 14.5v2.3", group: 2 },
    CatIconDef { key: "cloud", label_zh: "云端", label_en: "Cloud", keywords_zh: "备份 同步 网盘 存储", keywords_en: "sync backup drive cloud", path_d: "M7.35 19.25a4.7 4.7 0 1 1-.5-9.38 5.98 5.98 0 0 1 11.89 1.04 4.3 4.3 0 0 1-1.44 8.34Z", group: 2 },
    CatIconDef { key: "table", label_zh: "表格", label_en: "Tables", keywords_zh: "报表 账单 表单 Excel", keywords_en: "spreadsheet sheet invoice", path_d: "M6.25 4.7h11.5q3.3 0 3.3 3.3v8q0 3.3-3.3 3.3H6.25q-3.3 0-3.3-3.3V8q0-3.3 3.3-3.3ZM3 10.1h18M9.25 10.3v8.75", group: 2 },
    CatIconDef { key: "pie", label_zh: "预算", label_en: "Budget", keywords_zh: "比例 图表 财务 饼图", keywords_en: "pie chart ratio finance", path_d: "M10.25 3.3a9 9 0 1 0 10.45 10.45h-9.3q-1.15 0-1.15-1.15ZM14.35 2.55v6.1q0 1 1 1h6.1a8.3 8.3 0 0 0-7.1-7.1Z", group: 2 },
    CatIconDef { key: "city", label_zh: "公司", label_en: "Company", keywords_zh: "建筑 企业 规划 城市", keywords_en: "building enterprise office city", path_d: "M2.3 21h19.4M4 20.8V5.45q0-2.6 2.6-2.6H12q2.6 0 2.6 2.6V20.8M15 8h2.5q2.5 0 2.5 2.5v10.3M8.2 7.6h2.2m-2.2 4h2.2M9.3 21v-4.9", group: 2 },
    CatIconDef { key: "earth", label_zh: "网络", label_en: "Web", keywords_zh: "通用 地球 全球 网络 互联网", keywords_en: "Global globe world web international", path_d: "M3.3 12a8.7 8.7 0 1 0 17.4 0 8.7 8.7 0 1 0-17.4 0ZM3.6 12h16.8M12 3.4c-5 3.9-5 13.3 0 17.2 5-3.9 5-13.3 0-17.2Z", group: 2 },
    CatIconDef { key: "data", label_zh: "数据", label_en: "Data", keywords_zh: "数据库 存储 样本 数据集", keywords_en: "database storage dataset", path_d: "M4 6.1a8 3.2 0 1 0 16 0 8 3.2 0 1 0-16 0ZM4 6.1V18a8 3.2 0 0 0 16 0V6.1M4 12a8 3.2 0 0 0 16 0", group: 2 },
    CatIconDef { key: "graph", label_zh: "统计", label_en: "Stats", keywords_zh: "图表 分析 数据 柱状图", keywords_en: "chart analytics metrics report", path_d: "M3.1 19.8h17.8M5.75 15.6V9.45M12 15.6V3.6m6.25 12V6.35", group: 2 },
    CatIconDef { key: "code", label_zh: "开发", label_en: "Code", keywords_zh: "代码 编程 程序 技术", keywords_en: "programming software dev tech", path_d: "M7.05 6.9 2.7 11.3q-.7.7 0 1.4l4.35 4.4M16.95 6.9l4.35 4.4q.7.7 0 1.4l-4.35 4.4M13.7 4l-3.4 16", group: 2 },
    CatIconDef { key: "flask", label_zh: "研究", label_en: "Research", keywords_zh: "科研 实验 烧瓶 试剂 化学 理科", keywords_en: "science lab experiment chemistry", path_d: "M8.2 3h7.6M9.3 3v6.2L4.1 17.4c-1.27 2-.4 3.6 2 3.6h11.8c2.4 0 3.27-1.6 2-3.6l-5.2-8.2V3M7.7 12.6q2.2-.9 4.3.4t4.8.2", group: 2 },
    // 标记 / Status
    CatIconDef { key: "urgent", label_zh: "紧急", label_en: "Urgent", keywords_zh: "警告 警示 注意 紧急 重要", keywords_en: "alert warning important", path_d: "M9.82 4.6q2.18-3.95 4.36 0l7 12.6q1.72 3.22-1.95 3.22H4.77q-3.67 0-1.95-3.22ZM12 9v4.25m0 3.45h.05", group: 3 },
    CatIconDef { key: "question", label_zh: "待确认", label_en: "Question", keywords_zh: "问题 疑问 待确认 问号 需讨论", keywords_en: "ask pending check unsure", path_d: "M2.7 12a9.3 9.3 0 1 0 18.6 0 9.3 9.3 0 1 0-18.6 0ZM8.85 9.1c.22-3.8 6.2-3.95 6.2-.3 0 2.6-3.05 2.73-3.05 4.95m0 3.58h.05", group: 3 },
    CatIconDef { key: "progress", label_zh: "进行中", label_en: "Active", keywords_zh: "正在处理 进度 在读 未完成", keywords_en: "ongoing in progress reading", path_d: "M12 2.7a9.3 9.3 0 1 1-9.3 9.3M3.58 8.07q.42-.93 1.18-1.94M7.2 4.04q.9-.54 1.61-.78M12 12V6.5M12 12H16.25", group: 3 },
    CatIconDef { key: "pause", label_zh: "暂停", label_en: "Paused", keywords_zh: "搁置 挂起 暂停", keywords_en: "hold pause stopped", path_d: "M2.7 12a9.3 9.3 0 1 0 18.6 0 9.3 9.3 0 1 0-18.6 0ZM9.6 8.4v7.2m4.8-7.2v7.2", group: 3 },
    CatIconDef { key: "review", label_zh: "复核", label_en: "Review", keywords_zh: "查看 眼睛 待审核 检查 校对 再读 复习", keywords_en: "check view proofread reread", path_d: "M2.8 10.35C7.6 2.75 16.4 2.75 21.2 10.35q1 1.65 0 3.3c-4.8 7.6-13.6 7.6-18.4 0q-1-1.65 0-3.3ZM8.75 12a3.25 3.25 0 1 0 6.5 0 3.25 3.25 0 1 0-6.5 0Z", group: 3 },
    CatIconDef { key: "approved", label_zh: "通过", label_en: "Approved", keywords_zh: "验收 核准 审批 安全 已确认", keywords_en: "verified confirm accepted shield", path_d: "M12 2.75q4.45 2.3 8.05 2.95v5.55c0 4.6-3.53 8.23-8.05 10.06C7.48 19.48 3.95 15.85 3.95 11.25V5.7Q7.55 5.05 12 2.75ZM8.6 11.55l2.2 2.2 4.65-4.65", group: 3 },
    CatIconDef { key: "bell", label_zh: "提醒", label_en: "Reminder", keywords_zh: "闹铃 通知 提醒 到期", keywords_en: "bell alarm notice due", path_d: "M5.6 9.7c0-8.65 12.8-8.65 12.8 0 0 4.7 2.25 4.95 2.25 6.7q0 1.15-1.65 1.15H5q-1.65 0-1.65-1.15c0-1.75 2.25-2 2.25-6.7ZM10.15 20.6q1.85 1.55 3.7 0", group: 3 },
    CatIconDef { key: "hourglass", label_zh: "等待", label_en: "Waiting", keywords_zh: "待处理 沙漏 延时 排队", keywords_en: "wait pending queue", path_d: "M5 3.1h14M5 20.9h14M6.6 3.2V6c0 3.2 3.8 4 3.8 6s-3.8 2.8-3.8 6v2.8M17.4 3.2V6c0 3.2-3.8 4-3.8 6s3.8 2.8 3.8 6v2.8", group: 3 },
    CatIconDef { key: "sync", label_zh: "更新", label_en: "Update", keywords_zh: "同步 更新 重试 版本 修订", keywords_en: "sync refresh revise version", path_d: "M3.25 4v5.4h5.4M3.5 9.1a8.85 8.85 0 0 1 15.97-1.74M20.75 20v-5.4h-5.4m5.15.3a8.85 8.85 0 0 1-15.97 1.74", group: 3 },
    CatIconDef { key: "send", label_zh: "已发", label_en: "Sent", keywords_zh: "分享 发送 已提交 交付", keywords_en: "share send submit delivered", path_d: "M2.8 10 20 3.15q1.35-.5 1.05.95l-4.1 16.25q-.36 1.43-1.57.5l-5.78-4.5-3.9-1.95-3-2.85q-.95-.9.1-1.55ZM6 14.55l9.3-6.25", group: 3 },
    CatIconDef { key: "blocked", label_zh: "停用", label_en: "Blocked", keywords_zh: "禁止 取消 失效 作废 过期", keywords_en: "cancel expired disabled invalid", path_d: "M2.7 12a9.3 9.3 0 1 0 18.6 0 9.3 9.3 0 1 0-18.6 0ZM5.55 5.55l12.9 12.9", group: 3 },
    CatIconDef { key: "bolt", label_zh: "优先", label_en: "Priority", keywords_zh: "闪电 快速 优先 高优先级", keywords_en: "lightning fast priority", path_d: "M13.1 2.8 4.8 13q-.98 1.28.55 1.28h5.4L9.6 20.4q-.35 1.9 1.1.3l8.45-10.22q1.1-1.37-.54-1.37h-5.45l1.1-5.8q.37-1.91-1.16-.51Z", group: 3 },
    CatIconDef { key: "layers", label_zh: "分层", label_en: "Layers", keywords_zh: "图层 栈 分层 图像 设计 GIS", keywords_en: "stack layers design graphics", path_d: "M3 7.2 11 3.1q1-.5 2 0l8 4.1q1.17.6 0 1.2l-8 4.1q-1 .5-2 0L3 8.4q-1.17-.6 0-1.2ZM2.7 12.4l8.3 4.2q1 .5 2 0l8.3-4.2M2.7 16.75l8.3 4.2q1 .5 2 0l8.3-4.2", group: 3 },
    CatIconDef { key: "cube", label_zh: "模块", label_en: "Module", keywords_zh: "模型 模拟 三维 立方体 3D 设计", keywords_en: "Model 3d cube module package", path_d: "M11 2.95q1-.55 2 0l7 3.8q.95.52.95 1.63v7.3q0 1.11-.95 1.63l-7 3.8q-1 .55-2 0l-7-3.8q-.95-.52-.95-1.63v-7.3Q3.05 7.27 4 6.75ZM3.5 7.55 12 12l8.5-4.45M12 12v9.1", group: 3 },
    CatIconDef { key: "chart", label_zh: "趋势", label_en: "Trends", keywords_zh: "图表 数据 分析 折线图", keywords_en: "line chart growth analysis", path_d: "M3 3.5v14.6q0 2.2 2.2 2.2h15.9M6.9 14l4.5-5.05 3.65 2.85L21 5.3m-5 0h5v5", group: 3 },
    CatIconDef { key: "network", label_zh: "结构", label_en: "Structure", keywords_zh: "架构 网络 节点 关系 系统", keywords_en: "Network architecture nodes graph system", path_d: "M10.1 2.9h3.8q1.6 0 1.6 1.6v2.3q0 1.6-1.6 1.6h-3.8q-1.6 0-1.6-1.6V4.5q0-1.6 1.6-1.6ZM4.1 15.85h2.65q1.6 0 1.6 1.6v2.05q0 1.6-1.6 1.6H4.1q-1.6 0-1.6-1.6v-2.05q0-1.6 1.6-1.6Zm13.2 0h2.65q1.6 0 1.6 1.6v2.05q0 1.6-1.6 1.6H17.3q-1.6 0-1.6-1.6v-2.05q0-1.6 1.6-1.6ZM12 8.5v3.7M5.4 15.6v-2q0-1.4 1.4-1.4h10.4q1.4 0 1.4 1.4v2", group: 3 },
    // 生活 / Life
    CatIconDef { key: "home", label_zh: "家庭", label_en: "Home", keywords_zh: "居家 家庭 住房 生活", keywords_en: "house family life", path_d: "M3.4 10.8q0-1.4 1.1-2.29L10.35 3.6q1.65-1.4 3.3 0l5.85 4.91q1.1.89 1.1 2.29V18q0 3-3 3h-3.1v-5q0-2.5-2.5-2.5T9.5 16v5H6.4q-3 0-3-3Z", group: 4 },
    CatIconDef { key: "receipt", label_zh: "票据", label_en: "Receipt", keywords_zh: "发票 票据 报销 账单 费用", keywords_en: "invoice tax bills expense", path_d: "M5 20V5.6q0-2.65 2.65-2.65h8.7Q19 2.95 19 5.6V20q0 1.52-1.2.74L15.5 19 12 21.15 8.5 19l-2.3 1.74Q5 21.52 5 20ZM8.95 8.65h6.1M8.95 13h4.1", group: 4 },
    CatIconDef { key: "wallet", label_zh: "钱包", label_en: "Wallet", keywords_zh: "理财 收支 财务 银行 钱包", keywords_en: "finance money bank payment", path_d: "M18.9 8.1V6q0-3.6-3.35-2.8L5.2 5.4C1.4 6.23 2.4 9 5.4 9h13.1q2.75 0 2.75 2.75v6.3q0 2.75-2.75 2.75H6.15q-3.4 0-3.4-3.4V7.65M16.4 14.9h.4", group: 4 },
    CatIconDef { key: "health", label_zh: "健康", label_en: "Health", keywords_zh: "医疗 病历 医院 体检 保险", keywords_en: "care medical hospital insurance", path_d: "M6.4 3.1h11.2q3.3 0 3.3 3.3v11.2q0 3.3-3.3 3.3H6.4q-3.3 0-3.3-3.3V6.4q0-3.3 3.3-3.3ZM7.8 12h8.4M12 7.8v8.4", group: 4 },
    CatIconDef { key: "music", label_zh: "音乐", label_en: "Music", keywords_zh: "乐谱 音符 音乐 歌曲", keywords_en: "audio song score", path_d: "M9.2 17.6V6.75q0-1.75 1.6-2.12l7.66-1.68q1.54-.34 1.54 1.29v11.3M9.2 17.6a3.25 2.86 0 1 1-6.5 0 3.25 2.86 0 1 1 6.5 0ZM20 15.54a3.25 2.86 0 1 1-6.5 0 3.25 2.86 0 1 1 6.5 0Z", group: 4 },
    CatIconDef { key: "gift", label_zh: "礼物", label_en: "Gift", keywords_zh: "纪念 节日 生日 礼物", keywords_en: "present celebration holiday", path_d: "M5.65 8.6h12.7q2.2 0 2.2 2.2v1.05q0 1.68-1.75 1.68H5.2q-1.75 0-1.75-1.68V10.8q0-2.2 2.2-2.2ZM5.35 13.55v4.3q0 2.65 2.65 2.65h8q2.65 0 2.65-2.65v-4.3M12 20.2V8.5c0-8.2-9.5-4.65-3 0m3 0c0-8.2 9.5-4.65 3 0", group: 4 },
    CatIconDef { key: "coffee", label_zh: "休闲", label_en: "Leisure", keywords_zh: "休闲 咖啡 茶 随笔", keywords_en: "break coffee tea casual", path_d: "M3.3 8.1h13.6v5.7a6.8 6.8 0 0 1-13.6 0ZM17 8.3h1.45a3.3 3.3 0 0 1 0 6.6H17M7.3 2.75v1.85m5.3-1.85v1.85", group: 4 },
    CatIconDef { key: "camera", label_zh: "摄影", label_en: "Camera", keywords_zh: "照片 相册 摄影 影像", keywords_en: "photo album photography", path_d: "M6.1 6.9q1 0 1.55-1l.6-1.1Q8.78 3.7 10.1 3.7h3.8q1.32 0 1.85 1.1l.6 1.1q.55 1 1.55 1h.85q3 0 3 3v7.3q0 3-3 3H5.25q-3 0-3-3V9.9q0-3 3-3ZM8.35 13.1a3.65 3.65 0 1 0 7.3 0 3.65 3.65 0 1 0-7.3 0Z", group: 4 },
    CatIconDef { key: "map", label_zh: "地图", label_en: "Map", keywords_zh: "地理 测绘 GIS 空间 旅行", keywords_en: "geography travel gis", path_d: "M2.6 7q0-1.48 1.37-1.98l4-1.45q.82-.3 1.62 0l4.82 1.78q.8.3 1.62 0l4-1.45q1.37-.5 1.37 1v12.15q0 1.48-1.37 1.98l-4 1.45q-.82.3-1.62 0L9.59 18.7q-.8-.3-1.62 0l-4 1.45q-1.37.5-1.37-1ZM8.8 3.7v14.75m6.4-12.97v14.9", group: 4 },
    CatIconDef { key: "pin", label_zh: "地点", label_en: "Place", keywords_zh: "坐标 地图 定位 标记", keywords_en: "location marker coordinate", path_d: "M12 21.4c-1.45 0-7.45-6.14-7.45-11.31a7.45 7.45 0 0 1 14.9 0C19.45 15.26 13.45 21.4 12 21.4ZM9.35 9.94a2.65 2.65 0 1 1 5.3 0 2.65 2.65 0 1 1-5.3 0Z", group: 4 },
    CatIconDef { key: "nav", label_zh: "旅行", label_en: "Travel", keywords_zh: "罗盘 导航 方位 指南针", keywords_en: "Compass navigation direction explore", path_d: "M2.7 12a9.3 9.3 0 1 0 18.6 0 9.3 9.3 0 1 0-18.6 0ZM10.2 10.2l6.35-2.75-2.75 6.35-6.35 2.75Z", group: 4 },
    CatIconDef { key: "hill", label_zh: "户外", label_en: "Outdoors", keywords_zh: "山地 山峰 高程 地形 海拔", keywords_en: "Mountain terrain elevation peak", path_d: "M2.6 18.2 8.1 7q.95-1.95 1.9 0l2.5 5 3.2-6.65q.92-1.9 1.84 0l4.1 12.85q.52 1.77-1.2 1.77H3.8q-2.06 0-1.2-1.77ZM10.3 16.25l2.2-4.25", group: 4 },
    CatIconDef { key: "leaf", label_zh: "自然", label_en: "Nature", keywords_zh: "生态 植物 环境 自然 叶子", keywords_en: "Ecology nature plant environment leaf", path_d: "M5.9 18.1C.85 12.35 5 5.95 11.7 5.65q5.55-.25 8.15-2.65c2.15 11-2.87 20.08-13.95 15.1ZM3.1 21l11.7-11", group: 4 },
    CatIconDef { key: "waves", label_zh: "海洋", label_en: "Ocean", keywords_zh: "海浪 海洋 潮汐 水文 波浪", keywords_en: "Waves water ocean waves marine", path_d: "M2.85 5.45q2.28-2.1 4.57 0t4.57 0 4.57 0 4.57 0M2.85 12q2.28-2.1 4.57 0t4.57 0 4.57 0 4.57 0M2.85 18.55q2.28-2.1 4.57 0t4.57 0 4.57 0 4.57 0", group: 4 },
    CatIconDef { key: "sun", label_zh: "晴天", label_en: "Sunny", keywords_zh: "日照 太阳 气象 天气 气候", keywords_en: "Solar sun daylight weather", path_d: "M7.55 12a4.45 4.45 0 1 0 8.9 0 4.45 4.45 0 1 0-8.9 0ZM12 2.3v1.9M12 19.8v1.9M2.3 12h1.9M19.8 12h1.9M5.13 5.13l1.35 1.35M17.52 17.52l1.35 1.35M5.13 18.87l1.35-1.35M17.52 6.48l1.35-1.35", group: 4 },
    CatIconDef { key: "drop", label_zh: "水滴", label_en: "Water", keywords_zh: "水文 河流 降雨 湖泊 水滴", keywords_en: "Hydro water hydrology rain drop", path_d: "M12 2.7c-1.4 0-7.05 8.32-7.05 11.5a7.05 7.05 0 0 0 14.1 0C19.05 11.02 13.4 2.7 12 2.7ZM8.8 14.2q.2 2.5 2.5 3.1", group: 4 },
];

// Retain the original paths of saved collections without offering these specialized
// symbols in new collections. The editor still shows the current symbol in its quick row.
const LEGACY_ICONS: &[CatIconDef] = &[
    CatIconDef { key: "terminal", label_zh: "终端", label_en: "Terminal", keywords_zh: "程序 代码 命令 脚本 开发", keywords_en: "cli shell script command", path_d: "M4.5 4.5h15q2 0 2 2v11q0 2-2 2h-15q-2 0-2-2v-11q0-2 2-2Zm2 5 3 2.5-3 2.5m6.5 0h4.5", group: 0 },
    CatIconDef { key: "chip", label_zh: "芯片", label_en: "AI / CPU", keywords_zh: "机器学习 人工智能 计算机 硬件 AI", keywords_en: "hardware machine learning computer", path_d: "M5 5h14v14H5Zm4 4h6v6H9ZM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3", group: 0 },
    CatIconDef { key: "steps", label_zh: "流程", label_en: "Workflow", keywords_zh: "方法 步骤 分支 流程图 Git", keywords_en: "branch pipeline git flow", path_d: "M4 5a2 2 0 1 1 4 0 2 2 0 1 1-4 0Zm12 0a2 2 0 1 1 4 0 2 2 0 1 1-4 0ZM4 19a2 2 0 1 1 4 0 2 2 0 1 1-4 0ZM6 7v10M18 7v2q0 3-3 3H9q-3 0-3 4", group: 0 },
    CatIconDef { key: "sigma", label_zh: "数学", label_en: "Math", keywords_zh: "公式 求和 算法 模型", keywords_en: "formula algorithm calculus", path_d: "M19 7V4H5l8.1 8L5 20h14v-3", group: 0 },
    CatIconDef { key: "atom", label_zh: "物理", label_en: "Physics", keywords_zh: "原子 科学 能源", keywords_en: "atom science quantum energy", path_d: "M5 5c4-4 18 10 14 14S1 9 5 5Zm0 14C1 15 15 1 19 5S9 23 5 19Zm6.5-7h1", group: 0 },
    CatIconDef { key: "scope", label_zh: "显微", label_en: "Biology", keywords_zh: "生物 医学 实验 显微镜", keywords_en: "microscope medical research", path_d: "M5 21h15M7 17h7M8 3h5v10H8Zm2.5 10v1.5M13 7a7 7 0 0 1 0 14M6 21v-4", group: 0 },
    CatIconDef { key: "dna", label_zh: "基因", label_en: "Genetics", keywords_zh: "生命 医学 生物 DNA", keywords_en: "dna genome life health", path_d: "M6 2c0 10 12 10 12 20M18 2C18 12 6 12 6 22M7 5h10M9 9h6m-6 6h6m-8 4h10", group: 0 },
    CatIconDef { key: "tube", label_zh: "化学", label_en: "Chem", keywords_zh: "试管 实验 试剂", keywords_en: "test tube chemistry lab", path_d: "m13 2 9 9m-7-7L3.6 15.4a3.55 3.55 0 0 0 5 5L20 9M9 10h9M7 17h.5", group: 0 },
    CatIconDef { key: "orbit", label_zh: "天文", label_en: "Space", keywords_zh: "行星 轨道 宇宙 太空", keywords_en: "planet astronomy orbit", path_d: "M4 12a8 8 0 1 1 16 0 8 8 0 1 1-16 0Zm1.1.8c-9.1 9.8 3 6 9.1 1.9 4.6-3 12-10 4.3-8.4", group: 0 },
    CatIconDef { key: "signal", label_zh: "信号", label_en: "Signal", keywords_zh: "监测 波形 电子 数据", keywords_en: "wave monitor electronics", path_d: "M2 12h4l3-9 5.5 18 3.3-12 1 3H22", group: 0 },
    CatIconDef { key: "compass", label_zh: "工程", label_en: "Design", keywords_zh: "测绘 几何 绘图 制图", keywords_en: "drafting geometry engineering", path_d: "M9.5 5.5a2.5 2.5 0 1 1 5 0 2.5 2.5 0 1 1-5 0ZM11 8 4 21M13 8l7 13M4.5 11.5a9 9 0 0 0 15 0", group: 0 },
    CatIconDef { key: "radar", label_zh: "雷达", label_en: "Radar", keywords_zh: "探测 遥感 监测 信号", keywords_en: "sensor scan detection", path_d: "M21 12a9 9 0 1 1-9-9m4.7 9a4.7 4.7 0 1 1-4.7-4.7m0 4.7 8-8", group: 0 },
    CatIconDef { key: "satellite", label_zh: "卫星", label_en: "Satellite", keywords_zh: "遥感 航天 测绘 空间", keywords_en: "remote sensing aerospace", path_d: "m9 11 5-5 4 4-5 5Zm3-3L6 2 2 6l6 6m8 0 6 6-4 4-6-6m4-8 3-3M3 15a6 6 0 0 1 6 6m-6-3a3 3 0 0 1 3 3", group: 0 },
    CatIconDef { key: "pines", label_zh: "森林", label_en: "Forest", keywords_zh: "树木 植被 生态 环境", keywords_en: "trees vegetation woods", path_d: "M10 4 4.8 11h2.8l-5 7h14.8l-5-7h2.8ZM10 18v3m6-16 4.4 6h-2.2l3.5 6h-1.8", group: 0 },
    CatIconDef { key: "tide", label_zh: "海洋", label_en: "Ocean", keywords_zh: "海浪 水 潮汐 气候 日落", keywords_en: "sea tide coast climate", path_d: "M12 2v1.6M4.6 5l1.3 1.3M19.4 5l-1.3 1.3M2 11h2m16 0h2M7.1 11a4.9 4.9 0 0 1 9.8 0M2.2 15.1Q4.65 13.3 7.1 15.1t4.9 0 4.9 0 4.9 0M2.2 19.6Q4.65 17.8 7.1 19.6t4.9 0 4.9 0 4.9 0", group: 0 },
    CatIconDef { key: "ship", label_zh: "航海", label_en: "Vessel", keywords_zh: "海洋 调查 船舶 航行", keywords_en: "ship marine expedition", path_d: "M4.8 17.5 2 12l10-3 10 3-2.8 5.5M6 10V5.5h12V10m-8-4.5V3h4v2.5M12 9v7m-10 4q2.5 1.6 5 0t5 0q2.5 1.6 5 0t5 0", group: 0 },
    CatIconDef { key: "rain", label_zh: "降雨", label_en: "Rain", keywords_zh: "天气 气象 云朵 气候", keywords_en: "weather meteorology cloud", path_d: "M6 15a4 4 0 1 1 0-8 6.2 6.2 0 0 1 11.8 1.9A3.3 3.3 0 1 1 18.5 15M9 13l-1.6 5M14 13l-2.5 8m6-4-1 3", group: 0 },
    CatIconDef { key: "breeze", label_zh: "风场", label_en: "Wind", keywords_zh: "气象 大气 天气 气候", keywords_en: "atmosphere wind airflow", path_d: "M2 8h9a2.8 2.8 0 1 0-2.8-2.8M3 12h15.5a3 3 0 1 0-3-3M6 16h8a2.8 2.8 0 1 1-2.8 2.8", group: 0 },
    CatIconDef { key: "snow", label_zh: "冰雪", label_en: "Snow", keywords_zh: "极地 气候 温度 天气", keywords_en: "polar ice winter frost", path_d: "M12 2v20M3.3 7l17.4 10M3.3 17l17.4-10M9 4l3 2 3-2M9 20l3-2 3 2M4 10l3-1-.5-3M20 14l-3 1 .5 3M4 14l3 1-.5 3M20 10l-3-1 .5-3", group: 0 },
    CatIconDef { key: "temperature", label_zh: "温度", label_en: "Temp", keywords_zh: "气温 气候 气象 温度计", keywords_en: "temperature climate thermal", path_d: "M8 13V5a3.2 3.2 0 0 1 6.4 0v8a5 5 0 1 1-6.4 0Zm3.2-5v9M18 5h3m-3 4h2", group: 0 },
];

/// 40 curated preset colors with bilingual names.
pub const PALETTE: [CatColorDef; 40] = [
    // Quick row (0..8)
    CatColorDef { name_zh: "石墨灰", name_en: "Graphite", light: [0x8E, 0x8E, 0x93], dark: [0xA2, 0xA3, 0xAA] },
    CatColorDef { name_zh: "珊瑚红", name_en: "Coral Red", light: [0xEB, 0x50, 0x5C], dark: [0xF3, 0x6B, 0x74] },
    CatColorDef { name_zh: "橙色",   name_en: "Orange", light: [0xEF, 0x8C, 0x2C], dark: [0xF7, 0xA3, 0x56] },
    CatColorDef { name_zh: "黄色",   name_en: "Amber", light: [0xE9, 0xB5, 0x28], dark: [0xF2, 0xCC, 0x5B] },
    CatColorDef { name_zh: "绿色",   name_en: "Green", light: [0x3C, 0xBB, 0x75], dark: [0x58, 0xCA, 0x8A] },
    CatColorDef { name_zh: "青色",   name_en: "Teal", light: [0x2D, 0xB6, 0xB9], dark: [0x57, 0xC7, 0xCB] },
    CatColorDef { name_zh: "蓝色",   name_en: "Blue", light: [0x14, 0x7D, 0xED], dark: [0x36, 0x8F, 0xF5] },
    CatColorDef { name_zh: "紫色",   name_en: "Purple", light: [0x97, 0x59, 0xDC], dark: [0xAF, 0x8A, 0xEE] },
    // Pastel (8..16)
    CatColorDef { name_zh: "雾白",   name_en: "Mist", light: [0xF1, 0xF2, 0xF6], dark: [0xF1, 0xF2, 0xF6] },
    CatColorDef { name_zh: "淡粉",   name_en: "Blush", light: [0xFF, 0xD7, 0xE0], dark: [0xFF, 0xD7, 0xE0] },
    CatColorDef { name_zh: "杏白",   name_en: "Apricot", light: [0xFF, 0xDD, 0xC0], dark: [0xFF, 0xDD, 0xC0] },
    CatColorDef { name_zh: "奶黄",   name_en: "Cream", light: [0xFF, 0xF1, 0xAE], dark: [0xFF, 0xF1, 0xAE] },
    CatColorDef { name_zh: "浅薄荷", name_en: "Mint", light: [0xC2, 0xF5, 0xD0], dark: [0xC2, 0xF5, 0xD0] },
    CatColorDef { name_zh: "水蓝",   name_en: "Aqua", light: [0xBB, 0xF3, 0xF0], dark: [0xBB, 0xF3, 0xF0] },
    CatColorDef { name_zh: "冰蓝",   name_en: "Ice Blue", light: [0xC9, 0xE4, 0xFF], dark: [0xC9, 0xE4, 0xFF] },
    CatColorDef { name_zh: "浅丁香", name_en: "Lilac", light: [0xE9, 0xD9, 0xFF], dark: [0xE9, 0xD9, 0xFF] },
    // Soft (16..24)
    CatColorDef { name_zh: "银灰",   name_en: "Silver", light: [0xCA, 0xCC, 0xD3], dark: [0xCA, 0xCC, 0xD3] },
    CatColorDef { name_zh: "樱粉",   name_en: "Sakura", light: [0xFF, 0x9B, 0xAE], dark: [0xFF, 0x9B, 0xAE] },
    CatColorDef { name_zh: "杏橙",   name_en: "Peach", light: [0xFF, 0xBD, 0x88], dark: [0xFF, 0xBD, 0x88] },
    CatColorDef { name_zh: "柠黄",   name_en: "Lemon", light: [0xFF, 0xE0, 0x87], dark: [0xFF, 0xE0, 0x87] },
    CatColorDef { name_zh: "青绿",   name_en: "Sage", light: [0x8F, 0xE3, 0xB7], dark: [0x8F, 0xE3, 0xB7] },
    CatColorDef { name_zh: "浅青",   name_en: "Cyan", light: [0x83, 0xE1, 0xE2], dark: [0x83, 0xE1, 0xE2] },
    CatColorDef { name_zh: "天蓝",   name_en: "Sky Blue", light: [0x8D, 0xC4, 0xFF], dark: [0x8D, 0xC4, 0xFF] },
    CatColorDef { name_zh: "浅紫",   name_en: "Lavender", light: [0xCC, 0xAC, 0xF9], dark: [0xCC, 0xAC, 0xF9] },
    // Rich (24..32)
    CatColorDef { name_zh: "铅灰",   name_en: "Slate", light: [0x73, 0x75, 0x7E], dark: [0x73, 0x75, 0x7E] },
    CatColorDef { name_zh: "玫红",   name_en: "Rose", light: [0xD6, 0x46, 0x6E], dark: [0xD6, 0x46, 0x6E] },
    CatColorDef { name_zh: "赤橙",   name_en: "Rust", light: [0xDA, 0x74, 0x3D], dark: [0xDA, 0x74, 0x3D] },
    CatColorDef { name_zh: "琥珀",   name_en: "Gold", light: [0xD7, 0x9B, 0x2F], dark: [0xD7, 0x9B, 0x2F] },
    CatColorDef { name_zh: "松绿",   name_en: "Pine", light: [0x2C, 0x9E, 0x70], dark: [0x2C, 0x9E, 0x70] },
    CatColorDef { name_zh: "湖蓝",   name_en: "Lagoon", light: [0x29, 0x95, 0x9E], dark: [0x29, 0x95, 0x9E] },
    CatColorDef { name_zh: "靛蓝",   name_en: "Indigo", light: [0x47, 0x76, 0xCE], dark: [0x47, 0x76, 0xCE] },
    CatColorDef { name_zh: "兰紫",   name_en: "Violet", light: [0x88, 0x52, 0xC5], dark: [0x88, 0x52, 0xC5] },
    // Deep (32..40)
    CatColorDef { name_zh: "炭灰",   name_en: "Charcoal", light: [0x47, 0x48, 0x53], dark: [0x47, 0x48, 0x53] },
    CatColorDef { name_zh: "梅红",   name_en: "Plum", light: [0xA5, 0x37, 0x68], dark: [0xA5, 0x37, 0x68] },
    CatColorDef { name_zh: "赭石",   name_en: "Ochre", light: [0xAA, 0x5D, 0x45], dark: [0xAA, 0x5D, 0x45] },
    CatColorDef { name_zh: "黄褐",   name_en: "Bronze", light: [0x96, 0x71, 0x35], dark: [0x96, 0x71, 0x35] },
    CatColorDef { name_zh: "墨绿",   name_en: "Forest", light: [0x24, 0x6F, 0x59], dark: [0x24, 0x6F, 0x59] },
    CatColorDef { name_zh: "深青",   name_en: "Deep Teal", light: [0x24, 0x65, 0x7E], dark: [0x24, 0x65, 0x7E] },
    CatColorDef { name_zh: "靛青",   name_en: "Cobalt", light: [0x45, 0x51, 0xA4], dark: [0x45, 0x51, 0xA4] },
    CatColorDef { name_zh: "葡萄紫", name_en: "Grape", light: [0x65, 0x3D, 0x95], dark: [0x65, 0x3D, 0x95] },
];

/// Display order of the 5 rows in the "More Colors" palette matrix.
pub const PALETTE_ROW_STARTS: [usize; 5] = [8, 16, 0, 24, 32];

pub fn find_icon(key: &str) -> &'static CatIconDef {
    ICONS
        .iter()
        .chain(LEGACY_ICONS)
        .find(|i| i.key == key)
        .unwrap_or(&ICONS[0])
}

pub fn parse_hex_color(raw: &str) -> Option<Color32> {
    let s = raw.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

/// Resolve stored paint token (`"0"`..`"39"` or `"#RRGGBB"`) into a theme-adapted `Color32`.
pub fn resolve_paint(token: &str, is_dark: bool) -> Color32 {
    if let Ok(idx) = token.parse::<usize>()
        && let Some(def) = PALETTE.get(idx)
    {
        return def.color(is_dark);
    }
    if let Some(c) = parse_hex_color(token) {
        return c;
    }
    PALETTE[6].color(is_dark)
}

/// Keep small glyphs legible on the lightest dark surface (#484848) and
/// the light selection fill (#ececec). Never change the stored token or swatch.
pub fn resolve_icon_paint(token: &str, is_dark: bool) -> Color32 {
    let color = resolve_paint(token, is_dark);
    let linear = eframe::egui::Rgba::from(color);
    let y = 0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b();
    let (target, mix) = if is_dark && y < 0.30 {
        (1.0, (0.30 - y) / (1.0 - y))
    } else if !is_dark && y > 0.24 {
        (0.0, 1.0 - 0.24 / y)
    } else {
        return color;
    };
    let adjust = |v| v + (target - v) * mix;
    eframe::egui::Rgba::from_rgb(adjust(linear.r()), adjust(linear.g()), adjust(linear.b())).into()
}

pub fn paint_label(token: &str, lang: ResolvedLang) -> String {
    if let Ok(idx) = token.parse::<usize>()
        && let Some(def) = PALETTE.get(idx)
    {
        return def.label(lang).to_owned();
    }
    token.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_groups_keys_and_saved_symbols_stay_consistent() {
        let mut keys = std::collections::HashSet::new();
        for (i, def) in ICONS.iter().enumerate() {
            assert_eq!(def.group, i / 16, "{}", def.key);
            assert!(def.matches_query(&def.label_en.to_lowercase()));
            assert!(def.matches_query(def.label_zh));
        }
        for def in ICONS.iter().chain(LEGACY_ICONS) {
            assert!(keys.insert(def.key), "duplicate {}", def.key);
            assert_eq!(find_icon(def.key).path_d, def.path_d);
        }
        for old in crate::settings::CollectionIcon::ALL {
            let key = old.to_catalog_key();
            assert_eq!(find_icon(key).key, key);
        }
        assert_eq!(find_icon("satellite").key, "satellite");
        assert_eq!(find_icon("unknown").key, "folder");
    }

    #[test]
    fn color_swatches_keep_their_values_while_icons_retain_contrast() {
        let luminance = |color| {
            let rgb = eframe::egui::Rgba::from(color);
            0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b()
        };
        for (i, swatch) in PALETTE.iter().enumerate() {
            for dark in [true, false] {
                let token = i.to_string();
                assert_eq!(resolve_paint(&token, dark), swatch.color(dark));
                let ink = luminance(resolve_icon_paint(&token, dark)) + 0.05;
                let bg = luminance(Color32::from_gray(if dark { 72 } else { 236 })) + 0.05;
                assert!(ink.max(bg) / ink.min(bg) >= 3.0, "{token} dark={dark}");
            }
        }
        assert_eq!(resolve_paint("#FFFFFF", false), Color32::WHITE);
        assert_ne!(resolve_icon_paint("#FFFFFF", false), Color32::WHITE);
    }
}
