//! engine crate：CDP 客户端 + 引擎算法（搜索/过滤/话术/投递/调研/简历HTML）。
//! 对外导出冻结签名（tech-design §3.3.6）；Arc<Mutex<CdpClient>> 由 services 持有。
pub mod boss;
pub mod cdp;
pub mod collect;
pub mod filter;
pub mod greeting;
pub mod resume_html;
pub mod survey;

pub use boss::{apply_one, drain_plan, is_sent, open_chat, open_job, search, send_text, should_abort, throttle_apply, Job};
pub use cdp::CdpClient;
pub use collect::{collect, outcome as collect_outcome, UpsertFn};
pub use greeting::{make_greeting, parse_jd, skill_do};
pub use resume_html::render_resume_html;
pub use survey::{analyze, hit, skill_dict, stats_to_json, SurveyStat};
