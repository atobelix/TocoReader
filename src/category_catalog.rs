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
    pub legacy_path: Option<&'static str>,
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
    CatIconDef { key: "folder", label_zh: "文件夹", label_en: "Folder", keywords_zh: "分类 目录 资料", keywords_en: "category directory files", legacy_path: None, group: 0 },
    CatIconDef { key: "star", label_zh: "星标", label_en: "Star", keywords_zh: "重点 收藏 喜欢", keywords_en: "important favorite highlight", legacy_path: None, group: 0 },
    CatIconDef { key: "heart", label_zh: "喜欢", label_en: "Favorites", keywords_zh: "爱心 收藏 生活", keywords_en: "heart love life", legacy_path: None, group: 0 },
    CatIconDef { key: "tagbook", label_zh: "书签", label_en: "Bookmark", keywords_zh: "标记 收藏 阅读", keywords_en: "saved favorites reading", legacy_path: None, group: 0 },
    CatIconDef { key: "flag", label_zh: "重点", label_en: "Flag", keywords_zh: "计划 目标 旗帜 重点 里程碑 要紧", keywords_en: "Plan flag milestone priority", legacy_path: None, group: 0 },
    CatIconDef { key: "tag", label_zh: "标签", label_en: "Tag", keywords_zh: "标记 分类 专题", keywords_en: "label topic tag", legacy_path: None, group: 0 },
    CatIconDef { key: "pinboard", label_zh: "置顶", label_en: "Pinned", keywords_zh: "固定 重要 图钉", keywords_en: "pinboard important tack", legacy_path: None, group: 0 },
    CatIconDef { key: "done", label_zh: "完成", label_en: "Done", keywords_zh: "成功 已办 结束 审批 已读 已完成", keywords_en: "complete approved finished check read", legacy_path: None, group: 0 },
    CatIconDef { key: "paper", label_zh: "文档", label_en: "Document", keywords_zh: "论文 文章 报告 文件 pdf", keywords_en: "paper article report pdf file", legacy_path: None, group: 0 },
    CatIconDef { key: "book", label_zh: "书籍", label_en: "Book", keywords_zh: "教材 书本 阅读 课本", keywords_en: "textbook reading manual handbook", legacy_path: None, group: 0 },
    CatIconDef { key: "note", label_zh: "笔记", label_en: "Notes", keywords_zh: "笔记本 记录 手账", keywords_en: "notebook journal memo", legacy_path: None, group: 0 },
    CatIconDef { key: "checklist", label_zh: "待办", label_en: "Tasks", keywords_zh: "清单 任务 事项 清单 待处理", keywords_en: "todo checklist list plan todo", legacy_path: None, group: 0 },
    CatIconDef { key: "clock", label_zh: "稍后", label_en: "Later", keywords_zh: "时间 时钟 最近 稍后阅读 稍后读 待读", keywords_en: "time clock recent read later read later", legacy_path: None, group: 0 },
    CatIconDef { key: "case", label_zh: "工作", label_en: "Work", keywords_zh: "项目 公文包 商务", keywords_en: "project briefcase business office", legacy_path: None, group: 0 },
    CatIconDef { key: "cap", label_zh: "学业", label_en: "Study", keywords_zh: "学位 学生 毕业 学校 教育 课程", keywords_en: "education school university course thesis", legacy_path: None, group: 0 },
    CatIconDef { key: "box", label_zh: "归档", label_en: "Archive", keywords_zh: "存档 收纳 文件 资料", keywords_en: "archive box storage backup", legacy_path: None, group: 0 },
    // 阅读 / Reading
    CatIconDef { key: "shelf", label_zh: "书架", label_en: "Library", keywords_zh: "图书 书籍 资料库", keywords_en: "bookshelf library collection", legacy_path: None, group: 1 },
    CatIconDef { key: "journal", label_zh: "期刊", label_en: "Journal", keywords_zh: "杂志 新闻 文献 论文", keywords_en: "magazine news paper journal", legacy_path: None, group: 1 },
    CatIconDef { key: "quote", label_zh: "引文", label_en: "Quotes", keywords_zh: "引用 摘录 文献 参考", keywords_en: "citation excerpt reference", legacy_path: None, group: 1 },
    CatIconDef { key: "write", label_zh: "写作", label_en: "Writing", keywords_zh: "钢笔 创作 论文", keywords_en: "pen author essay writing", legacy_path: None, group: 1 },
    CatIconDef { key: "mark", label_zh: "标注", label_en: "Markup", keywords_zh: "高亮 荧光笔 标记", keywords_en: "highlight highlighter annotate", legacy_path: None, group: 1 },
    CatIconDef { key: "translate", label_zh: "翻译", label_en: "Language", keywords_zh: "语言 英语 外文", keywords_en: "translate foreign english", legacy_path: None, group: 1 },
    CatIconDef { key: "list", label_zh: "大纲", label_en: "Outline", keywords_zh: "提纲 章节 目录 索引", keywords_en: "toc index chapters list", legacy_path: None, group: 1 },
    CatIconDef { key: "stack", label_zh: "资料", label_en: "Docs", keywords_zh: "文稿 文件 原文 论文", keywords_en: "papers files stack documents", legacy_path: None, group: 1 },
    CatIconDef { key: "attach", label_zh: "附件", label_en: "Attach", keywords_zh: "材料 链接 曲别针", keywords_en: "attachment paperclip appendix", legacy_path: None, group: 1 },
    CatIconDef { key: "image", label_zh: "图片", label_en: "Images", keywords_zh: "插图 素材 照片 图集", keywords_en: "figure photo picture gallery", legacy_path: None, group: 1 },
    CatIconDef { key: "slides", label_zh: "课件", label_en: "Slides", keywords_zh: "演示 报告 ppt 课程", keywords_en: "presentation deck lecture ppt", legacy_path: None, group: 1 },
    CatIconDef { key: "lib", label_zh: "学术", label_en: "Academy", keywords_zh: "学院 学校 图书馆 建筑", keywords_en: "academic institute college museum", legacy_path: None, group: 1 },
    CatIconDef { key: "link", label_zh: "链接", label_en: "Links", keywords_zh: "网页 网址 参考 资源", keywords_en: "url web reference resource", legacy_path: None, group: 1 },
    CatIconDef { key: "draft", label_zh: "草稿", label_en: "Draft", keywords_zh: "初稿 编辑 铅笔 写作", keywords_en: "edit pencil manuscript", legacy_path: None, group: 1 },
    CatIconDef { key: "speech", label_zh: "批注", label_en: "Comments", keywords_zh: "评论 想法 阅读 讨论", keywords_en: "comment review discussion", legacy_path: None, group: 1 },
    CatIconDef { key: "bulb", label_zh: "灵感", label_en: "Ideas", keywords_zh: "想法 创意 灯泡", keywords_en: "idea creative tip thought", legacy_path: None, group: 1 },
    // 办公 / Office
    CatIconDef { key: "inbox", label_zh: "收件", label_en: "Inbox", keywords_zh: "邮件 信件 合同", keywords_en: "mail email contract inbox", legacy_path: None, group: 2 },
    CatIconDef { key: "calendar", label_zh: "日程", label_en: "Calendar", keywords_zh: "日历 计划 日期 会议", keywords_en: "schedule date meeting plan", legacy_path: None, group: 2 },
    CatIconDef { key: "goal", label_zh: "目标", label_en: "Goal", keywords_zh: "任务 靶心 绩效", keywords_en: "target okr focus", legacy_path: None, group: 2 },
    CatIconDef { key: "team", label_zh: "团队", label_en: "Team", keywords_zh: "成员 人员 合作 部门", keywords_en: "people group collaboration", legacy_path: None, group: 2 },
    CatIconDef { key: "person", label_zh: "个人", label_en: "Personal", keywords_zh: "用户 我的 简历 证件", keywords_en: "user profile resume private", legacy_path: None, group: 2 },
    CatIconDef { key: "prize", label_zh: "成果", label_en: "Awards", keywords_zh: "奖项 奖杯 竞赛 证书", keywords_en: "trophy award certificate", legacy_path: None, group: 2 },
    CatIconDef { key: "lock", label_zh: "私密", label_en: "Private", keywords_zh: "保密 锁定 安全 财务", keywords_en: "lock secure finance legal", legacy_path: None, group: 2 },
    CatIconDef { key: "cloud", label_zh: "云端", label_en: "Cloud", keywords_zh: "备份 同步 网盘 存储", keywords_en: "sync backup drive cloud", legacy_path: None, group: 2 },
    CatIconDef { key: "table", label_zh: "表格", label_en: "Tables", keywords_zh: "报表 账单 表单 Excel", keywords_en: "spreadsheet sheet invoice", legacy_path: None, group: 2 },
    CatIconDef { key: "pie", label_zh: "预算", label_en: "Budget", keywords_zh: "比例 图表 财务 饼图", keywords_en: "pie chart ratio finance", legacy_path: None, group: 2 },
    CatIconDef { key: "city", label_zh: "公司", label_en: "Company", keywords_zh: "建筑 企业 规划 城市", keywords_en: "building enterprise office city", legacy_path: None, group: 2 },
    CatIconDef { key: "earth", label_zh: "网络", label_en: "Web", keywords_zh: "通用 地球 全球 网络 互联网", keywords_en: "Global globe world web international", legacy_path: None, group: 2 },
    CatIconDef { key: "data", label_zh: "数据", label_en: "Data", keywords_zh: "数据库 存储 样本 数据集", keywords_en: "database storage dataset", legacy_path: None, group: 2 },
    CatIconDef { key: "graph", label_zh: "统计", label_en: "Stats", keywords_zh: "图表 分析 数据 柱状图", keywords_en: "chart analytics metrics report", legacy_path: None, group: 2 },
    CatIconDef { key: "code", label_zh: "开发", label_en: "Code", keywords_zh: "代码 编程 程序 技术", keywords_en: "programming software dev tech", legacy_path: None, group: 2 },
    CatIconDef { key: "flask", label_zh: "研究", label_en: "Research", keywords_zh: "科研 实验 烧瓶 试剂 化学 理科", keywords_en: "science lab experiment chemistry", legacy_path: None, group: 2 },
    // 标记 / Status
    CatIconDef { key: "urgent", label_zh: "紧急", label_en: "Urgent", keywords_zh: "警告 警示 注意 紧急 重要", keywords_en: "alert warning important", legacy_path: None, group: 3 },
    CatIconDef { key: "question", label_zh: "待确认", label_en: "Question", keywords_zh: "问题 疑问 待确认 问号 需讨论", keywords_en: "ask pending check unsure", legacy_path: None, group: 3 },
    CatIconDef { key: "progress", label_zh: "进行中", label_en: "Active", keywords_zh: "正在处理 进度 在读 未完成", keywords_en: "ongoing in progress reading", legacy_path: None, group: 3 },
    CatIconDef { key: "pause", label_zh: "暂停", label_en: "Paused", keywords_zh: "搁置 挂起 暂停", keywords_en: "hold pause stopped", legacy_path: None, group: 3 },
    CatIconDef { key: "review", label_zh: "复核", label_en: "Review", keywords_zh: "查看 眼睛 待审核 检查 校对 再读 复习", keywords_en: "check view proofread reread", legacy_path: None, group: 3 },
    CatIconDef { key: "approved", label_zh: "通过", label_en: "Approved", keywords_zh: "验收 核准 审批 安全 已确认", keywords_en: "verified confirm accepted shield", legacy_path: None, group: 3 },
    CatIconDef { key: "bell", label_zh: "提醒", label_en: "Reminder", keywords_zh: "闹铃 通知 提醒 到期", keywords_en: "bell alarm notice due", legacy_path: None, group: 3 },
    CatIconDef { key: "hourglass", label_zh: "等待", label_en: "Waiting", keywords_zh: "待处理 沙漏 延时 排队", keywords_en: "wait pending queue", legacy_path: None, group: 3 },
    CatIconDef { key: "sync", label_zh: "更新", label_en: "Update", keywords_zh: "同步 更新 重试 版本 修订", keywords_en: "sync refresh revise version", legacy_path: None, group: 3 },
    CatIconDef { key: "send", label_zh: "已发", label_en: "Sent", keywords_zh: "分享 发送 已提交 交付", keywords_en: "share send submit delivered", legacy_path: None, group: 3 },
    CatIconDef { key: "blocked", label_zh: "停用", label_en: "Blocked", keywords_zh: "禁止 取消 失效 作废 过期", keywords_en: "cancel expired disabled invalid", legacy_path: None, group: 3 },
    CatIconDef { key: "bolt", label_zh: "优先", label_en: "Priority", keywords_zh: "闪电 快速 优先 高优先级", keywords_en: "lightning fast priority", legacy_path: None, group: 3 },
    CatIconDef { key: "layers", label_zh: "分层", label_en: "Layers", keywords_zh: "图层 栈 分层 图像 设计 GIS", keywords_en: "stack layers design graphics", legacy_path: None, group: 3 },
    CatIconDef { key: "cube", label_zh: "模块", label_en: "Module", keywords_zh: "模型 模拟 三维 立方体 3D 设计", keywords_en: "Model 3d cube module package", legacy_path: None, group: 3 },
    CatIconDef { key: "chart", label_zh: "趋势", label_en: "Trends", keywords_zh: "图表 数据 分析 折线图", keywords_en: "line chart growth analysis", legacy_path: None, group: 3 },
    CatIconDef { key: "network", label_zh: "结构", label_en: "Structure", keywords_zh: "架构 网络 节点 关系 系统", keywords_en: "Network architecture nodes graph system", legacy_path: None, group: 3 },
    // 生活 / Life
    CatIconDef { key: "home", label_zh: "家庭", label_en: "Home", keywords_zh: "居家 家庭 住房 生活", keywords_en: "house family life", legacy_path: None, group: 4 },
    CatIconDef { key: "receipt", label_zh: "票据", label_en: "Receipt", keywords_zh: "发票 票据 报销 账单 费用", keywords_en: "invoice tax bills expense", legacy_path: None, group: 4 },
    CatIconDef { key: "wallet", label_zh: "钱包", label_en: "Wallet", keywords_zh: "理财 收支 财务 银行 钱包", keywords_en: "finance money bank payment", legacy_path: None, group: 4 },
    CatIconDef { key: "health", label_zh: "健康", label_en: "Health", keywords_zh: "医疗 病历 医院 体检 保险", keywords_en: "care medical hospital insurance", legacy_path: None, group: 4 },
    CatIconDef { key: "music", label_zh: "音乐", label_en: "Music", keywords_zh: "乐谱 音符 音乐 歌曲", keywords_en: "audio song score", legacy_path: None, group: 4 },
    CatIconDef { key: "gift", label_zh: "礼物", label_en: "Gift", keywords_zh: "纪念 节日 生日 礼物", keywords_en: "present celebration holiday", legacy_path: None, group: 4 },
    CatIconDef { key: "coffee", label_zh: "休闲", label_en: "Leisure", keywords_zh: "休闲 咖啡 茶 随笔", keywords_en: "break coffee tea casual", legacy_path: None, group: 4 },
    CatIconDef { key: "camera", label_zh: "摄影", label_en: "Camera", keywords_zh: "照片 相册 摄影 影像", keywords_en: "photo album photography", legacy_path: None, group: 4 },
    CatIconDef { key: "map", label_zh: "地图", label_en: "Map", keywords_zh: "地理 测绘 GIS 空间 旅行", keywords_en: "geography travel gis", legacy_path: None, group: 4 },
    CatIconDef { key: "pin", label_zh: "地点", label_en: "Place", keywords_zh: "坐标 地图 定位 标记", keywords_en: "location marker coordinate", legacy_path: None, group: 4 },
    CatIconDef { key: "nav", label_zh: "旅行", label_en: "Travel", keywords_zh: "罗盘 导航 方位 指南针", keywords_en: "Compass navigation direction explore", legacy_path: None, group: 4 },
    CatIconDef { key: "hill", label_zh: "户外", label_en: "Outdoors", keywords_zh: "山地 山峰 高程 地形 海拔", keywords_en: "Mountain terrain elevation peak", legacy_path: None, group: 4 },
    CatIconDef { key: "leaf", label_zh: "自然", label_en: "Nature", keywords_zh: "生态 植物 环境 自然 叶子", keywords_en: "Ecology nature plant environment leaf", legacy_path: None, group: 4 },
    CatIconDef { key: "waves", label_zh: "海洋", label_en: "Ocean", keywords_zh: "海浪 海洋 潮汐 水文 波浪", keywords_en: "Waves water ocean waves marine", legacy_path: None, group: 4 },
    CatIconDef { key: "sun", label_zh: "晴天", label_en: "Sunny", keywords_zh: "日照 太阳 气象 天气 气候", keywords_en: "Solar sun daylight weather", legacy_path: None, group: 4 },
    CatIconDef { key: "drop", label_zh: "水滴", label_en: "Water", keywords_zh: "水文 河流 降雨 湖泊 水滴", keywords_en: "Hydro water hydrology rain drop", legacy_path: None, group: 4 },
];

// Retain the original paths of saved collections without offering these specialized
// symbols in new collections. The editor still shows the current symbol in its quick row.
const LEGACY_ICONS: &[CatIconDef] = &[
    CatIconDef { key: "terminal", label_zh: "终端", label_en: "Terminal", keywords_zh: "程序 代码 命令 脚本 开发", keywords_en: "cli shell script command", legacy_path: Some("M4.5 4.5h15q2 0 2 2v11q0 2-2 2h-15q-2 0-2-2v-11q0-2 2-2Zm2 5 3 2.5-3 2.5m6.5 0h4.5"), group: 0 },
    CatIconDef { key: "chip", label_zh: "芯片", label_en: "AI / CPU", keywords_zh: "机器学习 人工智能 计算机 硬件 AI", keywords_en: "hardware machine learning computer", legacy_path: Some("M5 5h14v14H5Zm4 4h6v6H9ZM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3"), group: 0 },
    CatIconDef { key: "steps", label_zh: "流程", label_en: "Workflow", keywords_zh: "方法 步骤 分支 流程图 Git", keywords_en: "branch pipeline git flow", legacy_path: Some("M4 5a2 2 0 1 1 4 0 2 2 0 1 1-4 0Zm12 0a2 2 0 1 1 4 0 2 2 0 1 1-4 0ZM4 19a2 2 0 1 1 4 0 2 2 0 1 1-4 0ZM6 7v10M18 7v2q0 3-3 3H9q-3 0-3 4"), group: 0 },
    CatIconDef { key: "sigma", label_zh: "数学", label_en: "Math", keywords_zh: "公式 求和 算法 模型", keywords_en: "formula algorithm calculus", legacy_path: Some("M19 7V4H5l8.1 8L5 20h14v-3"), group: 0 },
    CatIconDef { key: "atom", label_zh: "物理", label_en: "Physics", keywords_zh: "原子 科学 能源", keywords_en: "atom science quantum energy", legacy_path: Some("M5 5c4-4 18 10 14 14S1 9 5 5Zm0 14C1 15 15 1 19 5S9 23 5 19Zm6.5-7h1"), group: 0 },
    CatIconDef { key: "scope", label_zh: "显微", label_en: "Biology", keywords_zh: "生物 医学 实验 显微镜", keywords_en: "microscope medical research", legacy_path: Some("M5 21h15M7 17h7M8 3h5v10H8Zm2.5 10v1.5M13 7a7 7 0 0 1 0 14M6 21v-4"), group: 0 },
    CatIconDef { key: "dna", label_zh: "基因", label_en: "Genetics", keywords_zh: "生命 医学 生物 DNA", keywords_en: "dna genome life health", legacy_path: Some("M6 2c0 10 12 10 12 20M18 2C18 12 6 12 6 22M7 5h10M9 9h6m-6 6h6m-8 4h10"), group: 0 },
    CatIconDef { key: "tube", label_zh: "化学", label_en: "Chem", keywords_zh: "试管 实验 试剂", keywords_en: "test tube chemistry lab", legacy_path: Some("m13 2 9 9m-7-7L3.6 15.4a3.55 3.55 0 0 0 5 5L20 9M9 10h9M7 17h.5"), group: 0 },
    CatIconDef { key: "orbit", label_zh: "天文", label_en: "Space", keywords_zh: "行星 轨道 宇宙 太空", keywords_en: "planet astronomy orbit", legacy_path: Some("M4 12a8 8 0 1 1 16 0 8 8 0 1 1-16 0Zm1.1.8c-9.1 9.8 3 6 9.1 1.9 4.6-3 12-10 4.3-8.4"), group: 0 },
    CatIconDef { key: "signal", label_zh: "信号", label_en: "Signal", keywords_zh: "监测 波形 电子 数据", keywords_en: "wave monitor electronics", legacy_path: Some("M2 12h4l3-9 5.5 18 3.3-12 1 3H22"), group: 0 },
    CatIconDef { key: "compass", label_zh: "工程", label_en: "Design", keywords_zh: "测绘 几何 绘图 制图", keywords_en: "drafting geometry engineering", legacy_path: Some("M9.5 5.5a2.5 2.5 0 1 1 5 0 2.5 2.5 0 1 1-5 0ZM11 8 4 21M13 8l7 13M4.5 11.5a9 9 0 0 0 15 0"), group: 0 },
    CatIconDef { key: "radar", label_zh: "雷达", label_en: "Radar", keywords_zh: "探测 遥感 监测 信号", keywords_en: "sensor scan detection", legacy_path: Some("M21 12a9 9 0 1 1-9-9m4.7 9a4.7 4.7 0 1 1-4.7-4.7m0 4.7 8-8"), group: 0 },
    CatIconDef { key: "satellite", label_zh: "卫星", label_en: "Satellite", keywords_zh: "遥感 航天 测绘 空间", keywords_en: "remote sensing aerospace", legacy_path: Some("m9 11 5-5 4 4-5 5Zm3-3L6 2 2 6l6 6m8 0 6 6-4 4-6-6m4-8 3-3M3 15a6 6 0 0 1 6 6m-6-3a3 3 0 0 1 3 3"), group: 0 },
    CatIconDef { key: "pines", label_zh: "森林", label_en: "Forest", keywords_zh: "树木 植被 生态 环境", keywords_en: "trees vegetation woods", legacy_path: Some("M10 4 4.8 11h2.8l-5 7h14.8l-5-7h2.8ZM10 18v3m6-16 4.4 6h-2.2l3.5 6h-1.8"), group: 0 },
    CatIconDef { key: "tide", label_zh: "海洋", label_en: "Ocean", keywords_zh: "海浪 水 潮汐 气候 日落", keywords_en: "sea tide coast climate", legacy_path: Some("M12 2v1.6M4.6 5l1.3 1.3M19.4 5l-1.3 1.3M2 11h2m16 0h2M7.1 11a4.9 4.9 0 0 1 9.8 0M2.2 15.1Q4.65 13.3 7.1 15.1t4.9 0 4.9 0 4.9 0M2.2 19.6Q4.65 17.8 7.1 19.6t4.9 0 4.9 0 4.9 0"), group: 0 },
    CatIconDef { key: "ship", label_zh: "航海", label_en: "Vessel", keywords_zh: "海洋 调查 船舶 航行", keywords_en: "ship marine expedition", legacy_path: Some("M4.8 17.5 2 12l10-3 10 3-2.8 5.5M6 10V5.5h12V10m-8-4.5V3h4v2.5M12 9v7m-10 4q2.5 1.6 5 0t5 0q2.5 1.6 5 0t5 0"), group: 0 },
    CatIconDef { key: "rain", label_zh: "降雨", label_en: "Rain", keywords_zh: "天气 气象 云朵 气候", keywords_en: "weather meteorology cloud", legacy_path: Some("M6 15a4 4 0 1 1 0-8 6.2 6.2 0 0 1 11.8 1.9A3.3 3.3 0 1 1 18.5 15M9 13l-1.6 5M14 13l-2.5 8m6-4-1 3"), group: 0 },
    CatIconDef { key: "breeze", label_zh: "风场", label_en: "Wind", keywords_zh: "气象 大气 天气 气候", keywords_en: "atmosphere wind airflow", legacy_path: Some("M2 8h9a2.8 2.8 0 1 0-2.8-2.8M3 12h15.5a3 3 0 1 0-3-3M6 16h8a2.8 2.8 0 1 1-2.8 2.8"), group: 0 },
    CatIconDef { key: "snow", label_zh: "冰雪", label_en: "Snow", keywords_zh: "极地 气候 温度 天气", keywords_en: "polar ice winter frost", legacy_path: Some("M12 2v20M3.3 7l17.4 10M3.3 17l17.4-10M9 4l3 2 3-2M9 20l3-2 3 2M4 10l3-1-.5-3M20 14l-3 1 .5 3M4 14l3 1-.5 3M20 10l-3-1 .5-3"), group: 0 },
    CatIconDef { key: "temperature", label_zh: "温度", label_en: "Temp", keywords_zh: "气温 气候 气象 温度计", keywords_en: "temperature climate thermal", legacy_path: Some("M8 13V5a3.2 3.2 0 0 1 6.4 0v8a5 5 0 1 1-6.4 0Zm3.2-5v9M18 5h3m-3 4h2"), group: 0 },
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
            assert_eq!(find_icon(def.key).legacy_path, def.legacy_path);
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
