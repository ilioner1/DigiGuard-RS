use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set, HashMap},
    env, fs, thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
const OWNER: i64 = 749141049;
const HELP: &str = include_str!("help.txt");
const LOCKS: &[&str] = &[
    "لینک",
    "آیدی",
    "گروه",
    "عکس",
    "فیلم",
    "صوت",
    "ویس",
    "استیکر",
    "گیف",
    "فایل",
    "فوروارد",
    "مخاطب",
    "نظرسنجی",
    "موقعیت",
    "رگبار",
    "متن",
    "هشتگ",
    "بازی",
    "ویدیو مسیج",
    "منشن",
];
type Res<T> = Result<T, &'static str>;
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn id(v: &V) -> i64 {
    v.as_i64().unwrap_or(0)
}
fn normalize(t: &str) -> String {
    t.trim()
        .replace('ي', "ی")
        .replace('ك', "ک")
        .replace('\u{200c}', " ")
        .chars()
        .map(|c| match c {
            '۰'..='۹' => char::from(b'0' + (c as u32 - 1776) as u8),
            '٠'..='٩' => char::from(b'0' + (c as u32 - 1632) as u8),
            _ => c,
        })
        .collect()
}
fn admin(v: &V) -> bool {
    matches!(s(&v["status"]), "creator" | "administrator")
}
fn allowed(v: &V, right: &str) -> bool {
    v["status"] == "creator" || (v["status"] == "administrator" && v[right] == true)
}
fn present(v: &V) -> bool {
    admin(v) || v["status"] == "member" || v["is_member"] == true
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Group {
    locks: Set<String>,
    filters: Set<String>,
    vip: Set<i64>,
    mods: Set<i64>,
    warn: Map<i64, u32>,
    banned: Set<i64>,
    muted: Map<i64, i64>,
    welcome: String,
    greet: bool,
    #[serde(skip)]
    joins: Map<i64, i64>,
    rules: String,
    link: String,
    channel: String,
    captcha: bool,
    pending: Map<i64, (i64, i64)>,
    limit: u32,
    count: usize,
    seconds: i64,
    night: Option<(i64, i64)>,
    answers: Map<String, String>,
}
impl Group {
    fn protected(&self, u: i64) -> bool {
        self.mods.contains(&u) || self.vip.contains(&u)
    }
    fn blocked(&self, m: &V, text: &str, time: i64) -> bool {
        let t = text.to_lowercase();
        let entity = |k: &str| {
            ["entities", "caption_entities"].iter().any(|f| {
                m[f].as_array()
                    .is_some_and(|a| a.iter().any(|e| e["type"] == k))
            })
        };
        let minute = (time / 60 + 210) % 1440;
        self.night.is_some_and(|(a, b)| {
            if a < b {
                minute >= a && minute < b
            } else {
                minute >= a || minute < b
            }
        }) || self.filters.iter().any(|w| t.contains(w))
            || self.locks.iter().any(|k| match k.as_str() {
                "گروه" => true,
                "لینک" => {
                    entity("url")
                        || entity("text_link")
                        || ["https://", "http://", "t.me/", "www.", "telegram.me/"]
                            .iter()
                            .any(|x| t.contains(x))
                }
                "آیدی" => t.contains('@'),
                "منشن" => entity("mention") || entity("text_mention"),
                "هشتگ" => t.contains('#'),
                "فوروارد" => !m["forward_origin"].is_null(),
                "متن" => m["text"].is_string(),
                other => [
                    ("عکس", "photo"),
                    ("فیلم", "video"),
                    ("صوت", "audio"),
                    ("ویس", "voice"),
                    ("استیکر", "sticker"),
                    ("گیف", "animation"),
                    ("فایل", "document"),
                    ("مخاطب", "contact"),
                    ("نظرسنجی", "poll"),
                    ("موقعیت", "location"),
                    ("بازی", "game"),
                    ("ویدیو مسیج", "video_note"),
                ]
                .iter()
                .any(|(a, b)| *a == other && !m[b].is_null()),
            })
    }
}
fn clock(t: &str) -> Option<i64> {
    let (h, m) = t.split_once(':')?;
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}
#[derive(Default)]
struct Flood(HashMap<(i64, i64), Vec<i64>>);
impl Flood {
    fn hit(&mut self, c: i64, u: i64, t: i64, g: &Group) -> bool {
        if self.0.len() > 5000 {
            self.0.retain(|_, v| v.last().is_some_and(|x| t - x < 120))
        }
        let v = self.0.entry((c, u)).or_default();
        v.retain(|x| t - x < g.seconds.max(5));
        let max = g.count.max(3);
        if v.len() >= max {
            return true;
        }
        v.push(t);
        false
    }
}
trait Api {
    fn call(&self, method: &str, data: V) -> Res<V>;
    fn member(&self, c: i64, u: i64) -> Res<V> {
        self.call("getChatMember", json!({"chat_id":c,"user_id":u}))
    }
    fn say(&self, c: i64, t: &str) -> Res<()> {
        self.call("sendMessage",json!({"chat_id":c,"text":t.chars().take(3900).collect::<String>(),"link_preview_options":{"is_disabled":true}}))?;
        Ok(())
    }
    fn delete(&self, c: i64, mid: i64) -> Res<()> {
        self.call("deleteMessage", json!({"chat_id":c,"message_id":mid}))?;
        Ok(())
    }
}
struct Telegram(ureq::Agent, String);
impl Api for Telegram {
    fn call(&self, method: &str, data: V) -> Res<V> {
        let r = self
            .0
            .post(&format!("https://api.telegram.org/bot{}/{method}", self.1))
            .timeout(Duration::from_secs(if method == "getUpdates" {
                50
            } else {
                12
            }))
            .send_json(data);
        let response = match r {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) => {
                eprintln!("{method} HTTP {code}");
                r
            }
            Err(_) => return Err("ارتباط با تلگرام برقرار نشد"),
        };
        let mut v: V = response.into_json().map_err(|_| "پاسخ نامعتبر")?;
        if v["ok"] != true {
            if let Some(n) = v["parameters"]["retry_after"].as_u64() {
                thread::sleep(Duration::from_secs(n.min(60)))
            }
            return Err("تلگرام درخواست را رد کرد. دسترسی بات و وضعیت کاربر را بررسی کنید.");
        }
        Ok(v["result"].take())
    }
}
fn list<T: std::fmt::Display>(a: impl Iterator<Item = T>) -> String {
    let v = a.map(|x| x.to_string()).collect::<Vec<_>>();
    if v.is_empty() {
        "خالی".into()
    } else {
        v.join("، ")
    }
}
fn panel(api: &impl Api, c: i64, g: &Group) -> Res<()> {
    let keys=LOCKS.chunks(3).map(|row|row.iter().map(|k|json!({"text":format!("{} {k}",if g.locks.contains(*k){"🔒"}else{"🔓"}),"callback_data":format!("toggle:{k}")})).collect::<Vec<_>>()).collect::<Vec<_>>();
    api.call("sendMessage",json!({"chat_id":c,"text":"مدیریت قفل‌ها • برای تغییر روی گزینه بزنید","reply_markup":{"inline_keyboard":keys}}))?;
    Ok(())
}
fn handle(api: &impl Api, bot: i64, name: &str, g: &mut Group, f: &mut Flood, up: &V) -> Res<()> {
    let me = &up["my_chat_member"];
    if me.is_object() {
        let chat = &me["chat"];
        if matches!(s(&chat["type"]), "group" | "supergroup")
            && !present(&me["old_chat_member"])
            && present(&me["new_chat_member"])
        {
            return api.say(
                id(&chat["id"]),
                "سلام، دیجی‌گاردم 👋 برای شروع من رو ادمین کن و «راهنما» بفرست.",
            );
        }
        return Ok(());
    }
    let event = &up["chat_member"];
    if event.is_object() {
        let old = present(&event["old_chat_member"]);
        let new = present(&event["new_chat_member"]);
        if old == new || !matches!(s(&event["chat"]["type"]), "group" | "supergroup") {
            return Ok(());
        }
        let user = &event["new_chat_member"]["user"];
        let mut msg = json!({"chat":event["chat"],"from":event["from"]});
        if new {
            msg["new_chat_members"] = json!([user]);
        } else {
            msg["left_chat_member"] = user.clone();
        }
        return handle(api, bot, name, g, f, &json!({"message":msg}));
    }
    let cb = &up["callback_query"];
    let click = !cb.is_null();
    let edit = !up["edited_message"].is_null();
    let m = if click {
        &cb["message"]
    } else if edit {
        &up["edited_message"]
    } else {
        &up["message"]
    };
    let c = id(&m["chat"]["id"]);
    let mid = id(&m["message_id"]);
    let u = id(if click {
        &cb["from"]["id"]
    } else {
        &m["from"]["id"]
    });
    let service = m["new_chat_members"].is_array() || m["left_chat_member"].is_object();
    if c == 0
        || (!service
            && (u <= 0 || (!click && (!m["sender_chat"].is_null() || m["from"]["is_bot"] == true))))
    {
        return Ok(());
    }
    let text = normalize(if click {
        s(&cb["data"])
    } else if m["text"].is_string() {
        s(&m["text"])
    } else {
        s(&m["caption"])
    });
    let mut cmd = text.trim_start_matches(['/', '!']);
    if text.starts_with('/') {
        let (head, tail) = cmd.split_once(' ').unwrap_or((cmd, ""));
        if let Some((a, b)) = head.split_once('@') {
            if !b.eq_ignore_ascii_case(name) {
                cmd = ""
            } else if tail.is_empty() {
                cmd = a
            }
        }
    }
    let say = |t: &str| api.say(c, t);
    if c > 0 {
        if edit || click {
            return Ok(());
        }
        if u == OWNER && c == u {
            if matches!(cmd, "panel" | "پنل" | "stats") {
                let n = fs::read_dir(".")
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|x| x.file_name().to_string_lossy().starts_with('-'))
                    .count();
                return say(&format!(
                    "پنل مالک • نسخه {}\nگروه‌های دارای فایل تنظیمات {n}\nتنظیم شروع متن\nحذف شروع",
                    env!("CARGO_PKG_VERSION")
                ));
            }
            if let Some(intro) = cmd.strip_prefix("تنظیم شروع ") {
                g.welcome = intro.to_owned();
                return say("ذخیره شد");
            }
            if cmd == "حذف شروع" {
                g.welcome.clear();
                return say("حذف شد");
            }
        }
        return say(if cmd == "start" && !g.welcome.is_empty() {
            &g.welcome
        } else {
            HELP
        });
    }
    let time = now();
    if let Some(left) = m["left_chat_member"]["id"].as_i64() {
        g.joins.remove(&left);
        g.mods.remove(&left);
        g.vip.remove(&left);
        g.pending.remove(&left);
        return Ok(());
    }
    if let Some(users) = m["new_chat_members"].as_array() {
        g.joins.retain(|_, t| time - *t < 60);
        for member in users {
            let x = id(&member["id"]);
            if member["is_bot"] == true || g.joins.contains_key(&x) {
                continue;
            }
            g.joins.insert(x, time);
            if g.greet {
                let w = if g.welcome.is_empty() {
                    "firstname، به groupname خوش آمدی 🌷"
                } else {
                    &g.welcome
                };
                say(&w
                    .replace("groupname", s(&m["chat"]["title"]))
                    .replace("firstname", s(&member["first_name"]))
                    .replace("lastname", s(&member["last_name"]))
                    .replace("userid", &x.to_string())
                    .replace("tag", s(&member["username"]))
                    .replace("grouprules", &g.rules)
                    .replace("grouplink", &g.link))?
            }
            if g.captcha && !g.protected(x) {
                let a = (x + time) % 8 + 1;
                let b = (mid + time) % 9 + 1;
                let ans = a + b;
                let keys = (0..3)
                    .map(|i| {
                        let n = ans + i - (time + x) % 3;
                        json!({"text":n.to_string(),"callback_data":format!("check:{x}:{n}")})
                    })
                    .collect::<Vec<_>>();
                api.call("sendMessage",json!({"chat_id":c,"text":format!("{}، حاصل {a} + {b} را انتخاب کن. تا دو دقیقه پیام‌های تأییدنشده حذف می‌شوند.",s(&member["first_name"])),"reply_markup":{"inline_keyboard":[keys]}}))?;
                g.pending.insert(x, (ans, time + 120));
            }
        }
        return Ok(());
    }
    g.pending.retain(|_, (_, until)| *until > time);
    if click {
        let answer = |t: &str| {
            api.call(
                "answerCallbackQuery",
                json!({"callback_query_id":cb["id"],"text":t}),
            )
            .map(|_| ())
        };
        if cmd.starts_with("check:") {
            if g.pending
                .get(&u)
                .is_some_and(|(n, _)| cmd == format!("check:{u}:{n}"))
            {
                g.pending.remove(&u);
                answer("تأیید شد")?;
                return api.delete(c, mid);
            }
            return answer("پاسخ اشتباه است یا این سؤال برای شما نیست");
        }
        if let Some(k) = cmd.strip_prefix("toggle:") {
            if LOCKS.contains(&k) && allowed(&api.member(c, u)?, "can_delete_messages") {
                if !g.locks.remove(k) {
                    g.locks.insert(k.into());
                }
                answer("ذخیره شد")?;
                api.delete(c, mid).ok();
                return panel(api, c, g);
            }
        }
        return answer("دسترسی ندارید");
    }
    let reply = &m["reply_to_message"];
    let rid = id(&reply["from"]["id"]);
    let rmid = id(&reply["message_id"]);
    let compact = cmd.split_whitespace().collect::<Vec<_>>().join(" ");
    let mention = format!("@{name}");
    let query = compact
        .split_once(' ')
        .filter(|(a, _)| a.eq_ignore_ascii_case(&mention))
        .map_or(compact.as_str(), |(_, b)| b);
    let query = query.trim_end_matches(['؟', '?', '!', '،']).trim_end();
    if matches!(query, "خوش آمد روشن" | "خوشامدگویی روشن") {
        cmd = "خوشامد روشن";
    }
    if matches!(query, "خوش آمد خاموش" | "خوشامدگویی خاموش") {
        cmd = "خوشامد خاموش";
    }
    let controls = [
        "بن",
        "حذف بن",
        "اخراج",
        "سکوت",
        "حذف سکوت",
        "اخطار",
        "حذف اخطار",
        "تنظیم مدیر",
        "حذف مدیر",
        "تنظیم ویژه",
        "حذف ویژه",
        "ban",
        "unban",
        "kick",
        "mute",
        "unmute",
        "warn",
        "del",
        "حذف",
        "سنجاق",
        "حذف سنجاق",
        "pin",
        "unpin",
        "قفل",
        "باز کردن",
        "بازکردن",
        "lock",
        "unlock",
        "تعداد",
        "زمان",
        "تنظیم",
        "فیلتر",
        "لیست",
        "پاکسازی",
        "خوشامد",
        "کپچا",
        "اجبار عضویت",
        "پنل",
        "panel",
        "پیکربندی",
        "افزودن پاسخ",
    ];
    let control = !edit
        && controls.iter().any(|k| {
            cmd == *k
                || cmd
                    .strip_prefix(k)
                    .is_some_and(|rest| rest.starts_with(' '))
        });
    let flood = !edit && g.locks.contains("رگبار") && f.hit(c, u, time, g);
    let violation = flood || g.pending.contains_key(&u) || g.blocked(m, &text, time);
    if !g.protected(u) && (violation || !g.channel.is_empty()) && !admin(&api.member(c, u)?) {
        if violation {
            return api.delete(c, mid);
        }
        let v = api.call("getChatMember", json!({"chat_id":g.channel,"user_id":u}))?;
        if !present(&v) {
            api.delete(c, mid)?;
            return say(&format!("ابتدا عضو {} شوید.", g.channel));
        }
    }
    if edit {
        return Ok(());
    }
    if query.eq_ignore_ascii_case(&mention)
        || matches!(
            query,
            "دیجی"
                | "دیجی آنتی"
                | "دیجی انتی"
                | "دیجی گارد"
                | "دیجیگارد"
                | "ربات"
                | "بات"
                | "پینگ"
        )
    {
        return say("جانم 👋 آنلاینم!\nلیست ادمین‌ها • راهنما • پنل");
    }
    if matches!(
        query,
        "admins"
            | "adminlist"
            | "لیست ادمین"
            | "لیست ادمین ها"
            | "لیست ادمینها"
            | "لیست ادمین های گروه"
            | "لیست ادمینای گروه"
            | "لیست مدیران"
            | "لیست مدیران گروه"
            | "ادمین ها"
            | "ادمینها"
            | "مدیران"
    ) {
        let Ok(result) = api.call("getChatAdministrators", json!({"chat_id":c})) else {
            return say("دریافت لیست ادمین‌ها از تلگرام ناموفق بود. دسترسی ربات را بررسی کنید.");
        };
        let mut lines = vec!["👑 مدیران تلگرام".to_string()];
        for role in ["creator", "administrator"] {
            for row in result.as_array().into_iter().flatten() {
                if row["status"] != role || row["user"]["is_bot"] == true {
                    continue;
                }
                let label = if role == "creator" {
                    "مالک"
                } else {
                    "ادمین"
                };
                if row["is_anonymous"] == true {
                    lines.push(format!("{label} ناشناس"));
                    continue;
                }
                let user = &row["user"];
                let full = format!("{} {}", s(&user["first_name"]), s(&user["last_name"]))
                    .replace(['\r', '\n'], " ");
                let tag = s(&user["username"]);
                let suffix = if tag.is_empty() {
                    String::new()
                } else {
                    format!(" • @{tag}")
                };
                lines.push(format!("{label} — {}{suffix}", full.trim()));
            }
        }
        if lines.len() == 1 {
            lines.push("مدیر انسانی پیدا نشد.".into());
        }
        if !g.mods.is_empty() {
            lines.push(format!("مدیران داخلی ربات\n{}", list(g.mods.iter())));
        }
        return say(&lines.join("\n"));
    }
    if matches!(query, "وضعیت خوشامد" | "خوشامد") {
        return say(if g.greet {
            "خوشامد روشن است ✅"
        } else {
            "خوشامد خاموش است. مدیر گروه «خوشامد روشن» بفرستد."
        });
    }
    match cmd {
        "start" | "help" | "راهنما" => return say(HELP),
        "ping" => return say("آنلاینم ✅"),
        "id" | "آیدی" => {
            return say(&format!(
                "گروه {c}\nکاربر {}",
                if rid > 0 { rid } else { u }
            ));
        }
        "rules" | "قوانین" | "دریافت قوانین" => {
            return say(if g.rules.is_empty() {
                "قوانین ثبت نشده"
            } else {
                &g.rules
            });
        }
        "link" | "دریافت لینک" => {
            return say(if g.link.is_empty() {
                "لینک ثبت نشده"
            } else {
                &g.link
            });
        }
        "roles" | "لیست مدیران ربات" => {
            return say(&format!("مدیران منصوب مالک گروه\n{}", list(g.mods.iter())));
        }
        "تنظیمات" | "settings" => {
            return say(&format!(
                "قفل‌ها {}\nکانال {}\nکپچا {}\nحد اخطار {}\nقفل خودکار {:?}",
                list(g.locks.iter()),
                g.channel,
                g.captcha,
                if g.limit == 0 { 3 } else { g.limit },
                g.night
            ));
        }
        _ => (),
    }
    if !control {
        if let Some(t) = g.answers.get(&text) {
            return say(t);
        }
        return Ok(());
    }
    let actor = api.member(c, u)?;
    let delegated = g.mods.contains(&u) && present(&actor);
    let creator = actor["status"] == "creator";
    if !admin(&actor) && !delegated {
        return Ok(());
    }
    let can = |right: &str| delegated || allowed(&actor, right);
    let done = || say("انجام شد ✅");
    let denied = || say("مجوز کافی ندارید.");
    if matches!(cmd, "سنجاق" | "حذف سنجاق" | "pin" | "unpin") {
        if !allowed(&actor, "can_pin_messages") {
            return denied();
        }
        let pin = matches!(cmd, "سنجاق" | "pin");
        let mut p = json!({"chat_id":c});
        if rmid > 0 {
            p["message_id"] = json!(rmid)
        } else if pin {
            return say("روی پیام ریپلای کنید");
        }
        api.call(
            if pin {
                "pinChatMessage"
            } else {
                "unpinChatMessage"
            },
            p,
        )?;
        return done();
    }
    if matches!(cmd, "حذف" | "del") && rmid > 0 {
        if !can("can_delete_messages") {
            return denied();
        }
        if rid > 0 && (g.protected(rid) || admin(&api.member(c, rid)?)) {
            return denied();
        }
        return api.delete(c, rmid);
    }
    for (key, op) in [
        ("حذف بن", "unban"),
        ("حذف سکوت", "unmute"),
        ("حذف اخطار", "clear"),
        ("تنظیم مدیر", "mod"),
        ("حذف مدیر", "demod"),
        ("تنظیم ویژه", "vip"),
        ("حذف ویژه", "unvip"),
        ("بن", "ban"),
        ("اخراج", "kick"),
        ("سکوت", "mute"),
        ("اخطار", "warn"),
        ("ban", "ban"),
        ("unban", "unban"),
        ("kick", "kick"),
        ("mute", "mute"),
        ("unmute", "unmute"),
        ("warn", "warn"),
    ] {
        let arg = if cmd == key {
            ""
        } else if let Some(v) = cmd.strip_prefix(&format!("{key} ")) {
            v
        } else {
            continue;
        };
        let target = if rid > 0 {
            rid
        } else {
            arg.parse().unwrap_or(0)
        };
        if target <= 0 || target == bot || !reply["sender_chat"].is_null() {
            return say("روی پیام کاربر ریپلای کنید یا شناسه عددی بدهید.");
        }
        if matches!(op, "mod" | "demod" | "vip" | "unvip") {
            if !creator {
                return denied();
            }
            match op {
                "mod" => {
                    if !present(&api.member(c, target)?) {
                        return say("کاربر عضو نیست");
                    }
                    g.mods.insert(target);
                }
                "demod" => {
                    g.mods.remove(&target);
                }
                "vip" => {
                    g.vip.insert(target);
                }
                _ => {
                    g.vip.remove(&target);
                }
            }
            return say(&format!("{key} • {target} ✅"));
        }
        if !can("can_restrict_members") {
            return denied();
        }
        if matches!(op, "ban" | "kick" | "mute" | "warn")
            && (target == u || g.protected(target) || admin(&api.member(c, target)?))
        {
            return say("این عملیات برای این کاربر مجاز نیست.");
        }
        let mut p = json!({"chat_id":c,"user_id":target});
        match op {
            "clear" => {
                g.warn.remove(&target);
            }
            "warn" | "ban" => {
                if op == "warn" {
                    let max = if g.limit == 0 { 3 } else { g.limit };
                    let n = g.warn.entry(target).or_default();
                    *n += 1;
                    if *n < max {
                        return say(&format!("اخطار {n} از {max}"));
                    }
                }
                api.call("banChatMember", p)?;
                g.warn.remove(&target);
                g.banned.insert(target);
                return say("کاربر مسدود شد.");
            }
            "unban" | "kick" => {
                p["only_if_banned"] = json!(op == "unban");
                api.call("unbanChatMember", p)?;
                g.banned.remove(&target);
            }
            "mute" | "unmute" => {
                let free = op == "unmute";
                let until = if !free && rid > 0 && !arg.is_empty() {
                    match arg.parse::<i64>() {
                        Ok(n @ 1..=525600) => time + 60 * n,
                        _ => return say("مدت سکوت باید بین ۱ و ۵۲۵۶۰۰ دقیقه باشد"),
                    }
                } else {
                    0
                };
                p["permissions"] = if free {
                    api.call("getChat", json!({"chat_id":c}))?["permissions"].clone()
                } else {
                    json!({"can_send_messages":false})
                };
                p["until_date"] = json!(until);
                p["use_independent_chat_permissions"] = json!(true);
                api.call("restrictChatMember", p)?;
                if free {
                    g.muted.remove(&target);
                } else {
                    g.muted.insert(target, until);
                }
            }
            _ => unreachable!(),
        }
        return done();
    }
    if !can("can_delete_messages") {
        return denied();
    }
    match cmd {
        "پنل" | "panel" | "پیکربندی" => return panel(api, c, g),
        "لیست بن" => return say(&list(g.banned.iter())),
        "لیست سکوت" => {
            g.muted.retain(|_, t| *t == 0 || *t > time);
            return say(&list(g.muted.keys()));
        }
        "لیست اخطار" => {
            return say(&list(g.warn.iter().map(|(x, n)| format!("{x} ({n})"))));
        }
        "لیست فیلتر" => return say(&list(g.filters.iter())),
        "لیست ویژه" => return say(&list(g.vip.iter())),
        "پاکسازی لیست مدیران" if creator => g.mods.clear(),
        "پاکسازی لیست ویژه" if creator => g.vip.clear(),
        "پاکسازی لیست فیلتر" => g.filters.clear(),
        "پاکسازی لیست اخطار" => g.warn.clear(),
        "حذف قفل خودکار" => g.night = None,
        "خوشامد روشن" => g.greet = true,
        "خوشامد خاموش" => g.greet = false,
        "کپچا روشن" => g.captcha = true,
        "کپچا خاموش" => {
            g.captcha = false;
            g.pending.clear()
        }
        "حذف خوشامد" => g.welcome.clear(),
        "حذف قوانین" => g.rules.clear(),
        "حذف لینک" => g.link.clear(),
        "اجبار عضویت غیرفعال" if creator => g.channel.clear(),
        _ => {
            for k in [
                "تنظیم قفل خودکار",
                "تنظیم خوشامد",
                "تنظیم قوانین",
                "تنظیم لینک",
                "تعداد رگبار",
                "زمان رگبار",
                "تعداد اخطار",
                "تنظیم کانال",
                "حذف فیلتر",
                "فیلتر کردن",
                "فیلتر",
                "قفل",
                "باز کردن",
                "بازکردن",
                "lock",
                "unlock",
                "افزودن پاسخ",
                "حذف پاسخ",
            ] {
                let Some(arg) = cmd
                    .strip_prefix(&format!("{k} "))
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                else {
                    continue;
                };
                let n = arg.parse::<u32>().unwrap_or_default();
                match k {
                    "تنظیم خوشامد" => {
                        g.welcome = arg.into();
                        g.greet = true
                    }
                    "تنظیم قوانین" => g.rules = arg.into(),
                    "تنظیم لینک" => g.link = arg.into(),
                    "تنظیم قفل خودکار" => {
                        let mut it = arg.split_whitespace().map(clock);
                        match (it.next(), it.next()) {
                            (Some(Some(a)), Some(Some(b))) if a != b => g.night = Some((a, b)),
                            _ => return say("مثال • تنظیم قفل خودکار 23:00 07:00"),
                        }
                    }
                    "تنظیم کانال" if creator && arg.starts_with('@') => {
                        let r = api.call("getChatMember", json!({"chat_id":arg,"user_id":bot}))?;
                        if !admin(&r) {
                            return say("ابتدا بات را مدیر کانال کنید");
                        }
                        g.channel = arg.into()
                    }
                    "فیلتر" | "فیلتر کردن" => {
                        g.filters.insert(arg.to_lowercase());
                    }
                    "حذف فیلتر" => {
                        g.filters.remove(&arg.to_lowercase());
                    }
                    "تعداد رگبار" if (3..=30).contains(&n) => g.count = n as usize,
                    "زمان رگبار" if (5..=120).contains(&n) => g.seconds = n as i64,
                    "تعداد اخطار" if (1..=10).contains(&n) => g.limit = n,
                    "قفل" | "lock" if LOCKS.contains(&arg) => {
                        g.locks.insert(arg.into());
                    }
                    "باز کردن" | "بازکردن" | "unlock" if LOCKS.contains(&arg) => {
                        g.locks.remove(arg);
                    }
                    "افزودن پاسخ" if creator => {
                        if let Some((q, a)) = arg.split_once('=') {
                            g.answers.insert(q.trim().into(), a.trim().into());
                        } else {
                            return say("افزودن پاسخ پرسش=پاسخ");
                        }
                    }
                    "حذف پاسخ" if creator => {
                        g.answers.remove(arg);
                    }
                    _ => return say("پارامتر یا مجوز معتبر نیست. راهنما را ببینید."),
                }
                return done();
            }
            return Ok(());
        }
    }
    done()
}
fn save(path: &str, data: &[u8]) -> std::io::Result<()> {
    let tmp = format!("{path}.new");
    fs::write(&tmp, data)?;
    fs::rename(tmp, path)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let token = env::var("BOT_TOKEN")?;
    let api = Telegram(ureq::AgentBuilder::new().redirects(0).build(), token);
    let me = api.call("getMe", json!({}))?;
    let bot = id(&me["id"]);
    let name = s(&me["username"]);
    if bot <= 0 {
        return Err("invalid bot".into());
    }
    println!("@{name}");
    if env::args().any(|a| a == "--check") {
        return Ok(());
    }
    fs::create_dir_all(bot.to_string())?;
    env::set_current_dir(bot.to_string())?;
    let mut groups = Map::<i64, Group>::new();
    let mut flood = Flood::default();
    let mut offset: i64 = if std::path::Path::new("offset").exists() {
        fs::read_to_string("offset")?.parse()?
    } else {
        0
    };
    api.call("deleteWebhook", json!({"drop_pending_updates":false}))?;
    loop {
        let Ok(batch)=api.call("getUpdates",json!({"timeout":35,"offset":offset,"allowed_updates":["message","edited_message","callback_query","my_chat_member","chat_member"]}))else{thread::sleep(Duration::from_secs(4));continue};
        for up in batch.as_array().ok_or("bad updates")? {
            let c = [
                "/chat_member/chat/id",
                "/message/chat/id",
                "/edited_message/chat/id",
                "/callback_query/message/chat/id",
            ]
            .iter()
            .find_map(|p| up.pointer(p)?.as_i64())
            .unwrap_or(0);
            let key = c.min(0);
            if up["my_chat_member"]["new_chat_member"]["status"] == "left"
                || up["my_chat_member"]["new_chat_member"]["status"] == "kicked"
            {
                let removed = id(&up["my_chat_member"]["chat"]["id"]);
                if removed < 0 {
                    groups.remove(&removed);
                    let path = format!("{removed}.json");
                    if std::path::Path::new(&path).exists() {
                        fs::remove_file(path)?;
                    }
                }
            }
            let path = format!("{key}.json");
            if let std::collections::btree_map::Entry::Vacant(e) = groups.entry(key) {
                e.insert(if std::path::Path::new(&path).exists() {
                    serde_json::from_slice(&fs::read(&path)?)?
                } else {
                    Group {
                        greet: key < 0,
                        ..Group::default()
                    }
                });
            }
            let g = groups.get_mut(&key).unwrap();
            let old = serde_json::to_vec(g)?;
            if let Err(err) = handle(&api, bot, name, g, &mut flood, up) {
                eprintln!("{err}");
                if up["message"]["reply_to_message"].is_object()
                    && up["message"]["text"].is_string()
                {
                    api.say(c, err).ok();
                }
            }
            let data = serde_json::to_vec(g)?;
            if old != data {
                save(&path, &data)?
            }
            offset = id(&up["update_id"]) + 1;
            save("offset", offset.to_string().as_bytes())?;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Mock(RefCell<Vec<(String, V)>>);
    impl Api for Mock {
        fn call(&self, k: &str, v: V) -> Res<V> {
            let x = id(&v["user_id"]);
            self.0.borrow_mut().push((k.into(), v));
            if k == "getChatAdministrators" {
                return Ok(
                    json!([{"status":"creator","user":{"first_name":"Sara","username":"sara"}},{"status":"administrator","is_anonymous":true,"user":{"first_name":"Hidden"}}]),
                );
            }
            if k == "getChatMember" {
                return Ok(match x {
                    1 => json!({"status":"creator"}),
                    2 => json!({"status":"administrator","can_delete_messages":true}),
                    _ => json!({"status":"member"}),
                });
            }
            Ok(json!(true))
        }
    }
    impl Mock {
        fn has(&self, k: &str) -> bool {
            self.0.borrow().iter().any(|(name, _)| name == k)
        }
        fn run(&self, g: &mut Group, u: i64, t: &str, x: i64) {
            handle(self,99,"dg",g,&mut Flood::default(),&json!({"message":{"chat":{"id":-1},"message_id":8,"from":{"id":u},"text":t,"reply_to_message":{"from":{"id":x},"message_id":7}}})).unwrap()
        }
    }
    #[test]
    fn no_implicit_group_power() {
        let a = Mock::default();
        for u in [OWNER, 2, 3] {
            a.run(&mut Group::default(), u, "بن", 4)
        }
        assert!(!a.has("banChatMember"))
    }
    #[test]
    fn local_grant_revoke() {
        let mut g = Group::default();
        let a = Mock::default();
        a.run(&mut g, 1, "تنظیم مدیر", OWNER);
        a.run(&mut g, OWNER, "بن", 4);
        assert!(a.has("banChatMember"));
        let b = Mock::default();
        b.run(&mut g, 1, "سکوت", OWNER);
        assert!(!b.has("restrictChatMember"));
        b.run(&mut g, 1, "حذف مدیر", OWNER);
        b.run(&mut g, OWNER, "بن", 4);
        assert!(!b.has("banChatMember"))
    }
    #[test]
    fn private_panel() {
        for u in [3, OWNER] {
            let a = Mock::default();
            handle(
                &a,
                99,
                "dg",
                &mut Group::default(),
                &mut Flood::default(),
                &json!({"message":{"chat":{"id":u},"from":{"id":u},"text":"/panel"}}),
            )
            .unwrap();
            assert_eq!(
                s(&a.0.borrow()[0].1["text"]).contains("پنل مالک"),
                u == OWNER
            )
        }
    }
    #[test]
    fn timed_mute() {
        let mut g = Group::default();
        Mock::default().run(&mut g, 1, "سکوت ۱۵", 4);
        assert!((899..=900).contains(&(g.muted[&4] - now())))
    }
    #[test]
    fn warning_limit() {
        let mut g = Group::default();
        let a = Mock::default();
        for _ in 0..2 {
            a.run(&mut g, 1, "اخطار", 4)
        }
        assert!(!a.has("banChatMember"));
        a.run(&mut g, 1, "اخطار", 4);
        assert!(a.has("banChatMember"))
    }
    #[test]
    fn flood_isolated() {
        let mut f = Flood::default();
        let g = Group::default();
        for _ in 0..3 {
            assert!(!f.hit(-1, 2, 100, &g))
        }
        assert!(f.hit(-1, 2, 100, &g));
        assert!(!f.hit(-2, 2, 100, &g));
        assert!(!f.hit(-1, 2, 106, &g))
    }
    #[test]
    fn link_and_save() {
        let mut g = Group::default();
        let a = Mock::default();
        a.run(&mut g, 2, "قفل لینک", 0);
        let mut g: Group = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        a.run(&mut g, 3, "t.me/example", 0);
        assert!(a.has("deleteMessage"))
    }
    #[test]
    fn reject_callback() {
        let mut g = Group::default();
        handle(&Mock::default(),99,"dg",&mut g,&mut Flood::default(),&json!({"callback_query":{"from":{"id":3},"message":{"chat":{"id":-1}},"data":"toggle:گروه"}})).unwrap();
        assert!(g.locks.is_empty())
    }
    #[test]
    fn protected_admin() {
        let a = Mock::default();
        a.run(&mut Group::default(), 1, "بن", 2);
        assert!(!a.has("banChatMember"))
    }
    #[test]
    fn group_calls() {
        let api = Mock::default();
        let mut g = Group::default();
        for t in [
            "دیجی",
            "@DG",
            "ربات؟",
            "لیست ادمین‌ها",
            "/admins@dg",
            "لیست مدیران",
            "@dg لیست ادمین ها",
            "/admins@other",
        ] {
            api.run(&mut g, 3, t, 0);
        }
        let calls = api.0.borrow();
        let replies: Vec<_> = calls
            .iter()
            .filter(|(k, _)| k == "sendMessage")
            .map(|(_, v)| s(&v["text"]))
            .collect();
        assert_eq!(replies.len(), 7);
        assert!(
            replies[3..]
                .iter()
                .all(|t| t.contains("@sara") && !t.contains("Hidden"))
        );
    }
    #[test]
    fn join_once_and_respect_toggle() {
        let api = Mock::default();
        let mut g = Group::default();
        api.run(&mut g, 1, "خوشامد روشن", 0);
        assert!(g.greet);
        let chat = json!({"id":-1,"type":"supergroup","title":"Rust"});
        let user = json!({"id":34,"first_name":"Maryam"});
        let join = json!({"chat_member":{"chat":chat,"from":{"id":1,"is_bot":true},"old_chat_member":{"status":"left"},"new_chat_member":{"status":"member","user":user}}});
        let service = json!({"message":{"chat":chat,"from":user,"new_chat_members":[user]}});
        let leave = json!({"message":{"chat":chat,"from":user,"left_chat_member":user}});
        for up in [&join, &service, &leave, &service, &join, &leave] {
            handle(&api, 99, "dg", &mut g, &mut Flood::default(), up).unwrap();
        }
        api.run(&mut g, 1, "خوشامد خاموش", 0);
        assert!(!g.greet);
        handle(&api, 99, "dg", &mut g, &mut Flood::default(), &join).unwrap();
        assert_eq!(
            api.0
                .borrow()
                .iter()
                .filter(|(_, v)| s(&v["text"]).contains("Maryam"))
                .count(),
            2
        );
    }
}
