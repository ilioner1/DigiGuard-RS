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
    "اسلش",
    "انگلیسی",
    "فارسی",
    "شماره",
    "هایپر",
    "بولد",
    "ایتالیک",
    "کد متن",
    "ریپلای",
    "پیام طولانی",
    "ایموجی",
    "دکمه شیشه ای",
    "ویرایش",
    "اپلیکیشن",
    "پیام سیستمی",
    "رسانه",
    "اینلاین",
    "پیام کوتاه",
    "ربات",
    "دستورات",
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
    #[serde(default = "default_welcome_enabled")]
    greet: bool,
    #[serde(skip)]
    last_join: Option<(i64, &'static str)>,
    reports_off: bool,
    vip_delegate_grantor: Option<i64>,
    media: Option<(String, String, String)>,
    length: Option<(usize, usize)>,
    slow: i64,
    #[serde(skip)]
    last: Map<i64, i64>,
    #[serde(skip)]
    activity: Map<i64, usize>,
    #[serde(skip)]
    reported: Map<i64, i64>,
    #[serde(skip)]
    reporters: Map<i64, i64>,
    #[serde(skip)]
    next_report: i64,
    #[serde(skip)]
    recent: std::collections::VecDeque<(i64, i64, i64)>,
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
                "رسانه" => [
                    "photo",
                    "animation",
                    "document",
                    "sticker",
                    "video",
                    "video_note",
                    "voice",
                    "audio",
                ]
                .iter()
                .any(|k| m[*k].is_object() || m[*k].is_array()),
                "اینلاین" => m["via_bot"].is_object(),
                "پیام کوتاه" => m["text"].is_string() && t.chars().count() < 3,
                "دستورات" => entity("bot_command"),
                "اسلش" => t.starts_with('/'),
                "انگلیسی" => t.chars().any(|ch| ch.is_ascii_alphabetic()),
                "فارسی" => t
                    .chars()
                    .any(|ch| ('؀'..='ۿ').contains(&ch) && ch.is_alphabetic()),
                "شماره" => {
                    entity("phone_number")
                        || t.split(|ch: char| !ch.is_ascii_digit())
                            .any(|n| n.len() >= 10)
                }
                "هایپر" => entity("text_link"),
                "بولد" => entity("bold"),
                "ایتالیک" => entity("italic"),
                "کد متن" => entity("code") || entity("pre"),
                "ریپلای" => m["reply_to_message"].is_object(),
                "پیام طولانی" => t.chars().count() > 500,
                "ایموجی" => {
                    entity("custom_emoji")
                        || t.chars()
                            .any(|ch| matches!(ch as u32,0x1f300..=0x1faff|0x2600..=0x27bf))
                }
                "دکمه شیشه ای" => m["reply_markup"].is_object(),
                "ویرایش" => m["edit_date"].is_number(),
                "اپلیکیشن" => s(&m["document"]["file_name"])
                    .to_lowercase()
                    .ends_with(".apk"),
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
fn transcode(input: Vec<u8>, sticker: bool) -> Res<Vec<u8>> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let codec = if input.starts_with(&[0xff, 0xd8, 0xff]) {
        "mjpeg"
    } else if input.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if input.starts_with(b"RIFF") && input.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        return Err("فایل باید عکس JPEG، PNG یا WebP ثابت باشد.");
    };
    let mut cmd = Command::new("timeout");
    cmd.args([
        "-k",
        "1",
        "8",
        "ffmpeg",
        "-v",
        "error",
        "-nostdin",
        "-threads",
        "1",
        "-filter_threads",
        "1",
        "-max_pixels",
        "20000000",
        "-f",
        "image2pipe",
        "-c:v",
        codec,
        "-i",
        "pipe:0",
        "-frames:v",
        "1",
        "-threads",
        "1",
    ]);
    if sticker {
        cmd.args(["-vf","scale=512:512:force_original_aspect_ratio=decrease:flags=lanczos,format=rgba,pad=512:512:(ow-iw)/2:(oh-ih)/2:color=black@0","-c:v","libwebp","-quality","85","-f","image2pipe","pipe:1"]);
    } else {
        cmd.args(["-vf","format=rgba,split[fg][bg];[bg]drawbox=color=white@1:t=fill:replace=1[white];[white][fg]overlay=format=auto,format=yuvj420p","-c:v","mjpeg","-q:v","2","-f","image2pipe","pipe:1"]);
    }
    let error = "تبدیل انجام نشد. فایل یا نصب FFmpeg را بررسی کنید.";
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| error)?;
    let mut pipe = child.stdin.take().ok_or(error)?;
    let writer = thread::spawn(move || pipe.write_all(&input));
    let result = child.wait_with_output().map_err(|_| error)?;
    if !result.status.success() || result.stdout.is_empty() || !matches!(writer.join(), Ok(Ok(())))
    {
        return Err(error);
    }
    if sticker && result.stdout.len() > 512 * 1024 {
        return Err("حجم استیکر بیش از حد مجاز است. عکس ساده‌تری بفرستید.");
    }
    Ok(result.stdout)
}
fn conversion(api: &impl Api, m: &V, cmd: &str) -> Option<Res<()>> {
    if let Some(result) = pack_command(api, m, cmd) {
        return Some(result);
    }
    let target = match cmd {
        "استیکر"
        | "استیکر کن"
        | "استیکرش کن"
        | "تبدیل به استیکر"
        | "عکس به استیکر"
        | "تبدیل عکس به استیکر"
        | "sticker"
        | "tosticker" => Some(true),
        "عکس"
        | "عکس کن"
        | "عکسش کن"
        | "تبدیل به عکس"
        | "استیکر به عکس"
        | "تبدیل استیکر به عکس"
        | "photo"
        | "tophoto" => Some(false),
        "تبدیل" | "تبدیل کن" => None,
        _ => return None,
    };
    let c = id(&m["chat"]["id"]);
    let media = if m["reply_to_message"].is_object() {
        &m["reply_to_message"]
    } else {
        m
    };
    let st = &media["sticker"];
    if st["is_animated"] == true || st["is_video"] == true {
        return Some(api.say(c, "فقط استیکر ثابت قابل تبدیل است."));
    }
    let to_sticker = target.unwrap_or(!st.is_object());
    let src = if to_sticker {
        media["photo"]
            .as_array()
            .and_then(|v| v.last())
            .unwrap_or(&media["document"])
    } else {
        st
    };
    let file = s(&src["file_id"]);
    if file.is_empty() {
        return Some(api.say(
            c,
            if to_sticker {
                "روی عکس ریپلای کن و بنویس «استیکر»."
            } else {
                "روی استیکر ثابت ریپلای کن و بنویس «عکس»."
            },
        ));
    }
    if id(&src["file_size"]) > 8 * 1024 * 1024 {
        return Some(api.say(c, "حداکثر حجم ورودی ۸ مگابایت است."));
    }
    Some(
        api.convert(m, file, to_sticker)
            .or_else(|err| api.say(c, err)),
    )
}

trait Api {
    fn convert(&self, m: &V, file: &str, sticker: bool) -> Res<()>;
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
fn pack_path(user: i64) -> String {
    format!("stickers-{user}.txt")
}
fn add_personal(api: &impl Api, owner: &V, username: &str, file: &V, path: &str) -> Res<String> {
    use std::io::Read;
    let u = id(&owner["id"]);
    if u <= 0 || username.is_empty() {
        return Err("حساب معتبر نیست.");
    }
    let item = json!({"sticker":file["file_id"],"format":"static","emoji_list":["🙂"]});
    let previous = fs::read_to_string(path).unwrap_or_default();
    if !previous.is_empty() {
        let added = api.call(
            "addStickerToSet",
            json!({"user_id":u,"name":previous,"sticker":item}),
        );
        if added.is_ok() {
            return Ok(previous);
        }
        let set = api.call("getStickerSet", json!({"name":previous}))?;
        if set["stickers"].as_array().map_or(0, Vec::len) < 120 {
            return Err("افزودن استیکر ممکن نشد.");
        }
    }
    let err = "ذخیره پک شخصی ممکن نشد.";
    let mut bytes = [0u8; 8];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| err)?;
    let name = format!("dg{:016x}_by_{}", u64::from_be_bytes(bytes), username);
    let first = s(&owner["first_name"]).chars().take(30).collect::<String>();
    api.call("createNewStickerSet",json!({"user_id":u,"name":name,"title":format!("🎨 {first} • DigiGuard"),"stickers":[item]}))?;
    save(path, name.as_bytes()).map_err(|_| err)?;
    Ok(name)
}
fn pack_command(api: &impl Api, m: &V, cmd: &str) -> Option<Res<()>> {
    if !matches!(cmd, "پک من" | "پک استیکر من" | "mypack") {
        return None;
    }
    let c = id(&m["chat"]["id"]);
    let name = fs::read_to_string(pack_path(id(&m["from"]["id"]))).unwrap_or_default();
    Some(if name.is_empty() {
        api.say(
            c,
            "روی عکس ریپلای کن و بنویس «عکس به استیکر» تا پک خودت ساخته بشه.",
        )
    } else {
        api.say(c, &format!("https://t.me/addstickers/{name}"))
    })
}

struct Telegram(ureq::Agent, String, String);
impl Telegram {
    fn convert(&self, m: &V, file: &str, sticker: bool) -> Res<()> {
        use std::io::Read;
        let info = self.call("getFile", json!({"file_id":file}))?;
        let path = info["file_path"].as_str().ok_or("فایل در دسترس نیست.")?;
        let err = "دریافت فایل از تلگرام انجام نشد.";
        let mut input = Vec::new();
        self.0
            .get(&format!(
                "https://api.telegram.org/file/bot{}/{path}",
                self.1
            ))
            .timeout(Duration::from_secs(12))
            .call()
            .map_err(|_| err)?
            .into_reader()
            .take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut input)
            .map_err(|_| err)?;
        if input.len() > 8 * 1024 * 1024 {
            return Err("حجم فایل بیشتر از ۸ مگابایت است.");
        }
        let data = transcode(input, sticker)?;
        let mut fields = vec![
            ("chat_id", m["chat"]["id"].to_string()),
            (
                "reply_parameters",
                json!({"message_id":m["message_id"],"allow_sending_without_reply":true})
                    .to_string(),
            ),
        ];
        if m["is_topic_message"] == true {
            fields.push(("message_thread_id", m["message_thread_id"].to_string()))
        }
        if !sticker {
            return self.upload("sendPhoto", fields, &data).map(|_| ());
        }
        let user = &m["from"];
        let uid = id(&user["id"]);
        let pack=self.upload("uploadStickerFile",vec![("user_id",uid.to_string()),("sticker_format","static".into())],&data)
            .and_then(|file|{
                let name=add_personal(self,user,&self.2,&file,&pack_path(uid))?;
                let set=self.call("getStickerSet",json!({"name":name})).ok();
                let selected=set.as_ref().and_then(|v|v["stickers"].as_array()).and_then(|items|items.iter().find(|item|item["file_unique_id"]==file["file_unique_id"]));
                if let Some(item)=selected{
                    let mut p=json!({"chat_id":m["chat"]["id"],"sticker":item["file_id"],"reply_parameters":{"message_id":m["message_id"],"allow_sending_without_reply":true},"reply_markup":{"inline_keyboard":[[{"text":"🎨 مشاهده پک","url":format!("https://t.me/addstickers/{name}")}]]}});
                    if m["is_topic_message"]==true{p["message_thread_id"]=m["message_thread_id"].clone()}
                    if self.call("sendSticker",p).is_ok(){return Ok(None)}
                }
                Ok(Some(name))
            });
        match pack {
            Ok(None) => Ok(()),
            Ok(Some(name)) => {
                fields.push(("reply_markup",json!({"inline_keyboard":[[{"text":"🎨 مشاهده پک","url":format!("https://t.me/addstickers/{name}")}]]}).to_string()));
                self.upload("sendSticker", fields, &data).map(|_| ())
            }
            Err(_) => {
                self.upload("sendSticker", fields, &data)?;
                self.say(id(&m["chat"]["id"]),"استیکر آماده شد، اما ذخیره در پک تأیید نشد. در خصوصی ربات /start بزن و دوباره امتحان کن.")
            }
        }
    }
    fn upload(&self, method: &str, fields: Vec<(&str, String)>, data: &[u8]) -> Res<V> {
        let (key, ext, mime) = if method == "sendPhoto" {
            ("photo", "jpg", "image/jpeg")
        } else {
            ("sticker", "webp", "image/webp")
        };
        let boundary = format!("DigiGuard{}{}", now(), data.len());
        let mut body = Vec::new();
        for (k, v) in fields {
            body.extend(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"; filename=\"converted.{ext}\"\r\nContent-Type: {mime}\r\n\r\n").as_bytes());
        body.extend(data);
        body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
        let err = "ارسال فایل تبدیل‌شده ناموفق بود. مجوز ارسال رسانه و استیکر را بررسی کنید.";
        let reply: V = self
            .0
            .post(&format!("https://api.telegram.org/bot{}/{method}", self.1))
            .timeout(Duration::from_secs(15))
            .set(
                "Content-Type",
                &format!("multipart/form-data; boundary={boundary}"),
            )
            .send_bytes(&body)
            .map_err(|_| err)?
            .into_json()
            .map_err(|_| err)?;
        if reply["ok"] == true {
            Ok(reply["result"].clone())
        } else {
            Err(err)
        }
    }
}
impl Api for Telegram {
    fn convert(&self, m: &V, file: &str, sticker: bool) -> Res<()> {
        Telegram::convert(self, m, file, sticker)
    }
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
            if method == "sendMessage" {
                let desc = s(&v["description"]);
                let reason = if desc.contains("parse entities") {
                    "invalid formatting"
                } else if desc.contains("not enough rights")
                    || desc.contains("CHAT_WRITE_FORBIDDEN")
                {
                    "missing send permission"
                } else if desc.contains("TOPIC_CLOSED") {
                    "topic closed"
                } else {
                    "request rejected"
                };
                eprintln!("sendMessage: {reason}");
            }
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
fn respond(
    api: &impl Api,
    m: &V,
    text: &str,
    keys: Vec<Vec<V>>,
    edit: bool,
    html: bool,
) -> Res<()> {
    let mut p = json!({"chat_id":m["chat"]["id"],"text":text.chars().take(3900).collect::<String>(),"link_preview_options":{"is_disabled":true}});
    if html {
        p["parse_mode"] = json!("HTML")
    }
    if edit || !keys.is_empty() {
        p["reply_markup"] = json!({"inline_keyboard":keys})
    }
    let method = if edit {
        p["message_id"] = m["message_id"].clone();
        "editMessageText"
    } else {
        if id(&m["message_id"]) > 0
            && m["new_chat_members"].is_null()
            && m["left_chat_member"].is_null()
        {
            p["reply_parameters"] =
                json!({"message_id":m["message_id"],"allow_sending_without_reply":true});
        }
        if m["is_topic_message"] == true {
            p["message_thread_id"] = m["message_thread_id"].clone()
        }
        "sendMessage"
    };
    api.call(method, p).map(|_| ())
}
fn button(t: &str, key: &str) -> V {
    json!({"text":t,"callback_data":key})
}
fn state(on: bool) -> &'static str {
    if on { "روشن" } else { "خاموش" }
}
fn summary(g: &Group) -> String {
    let night = match g.night {
        Some((a, b)) => format!("{:02}:{:02} تا {:02}:{:02}", a / 60, a % 60, b / 60, b % 60),
        None => "خاموش".into(),
    };
    format!(
        "⚙️ تنظیمات گروه\n\n🔒 قفل‌های فعال ◂ {}\n🌷 خوشامد ◂ {}\n🚩 گزارش ◂ {}\n🧩 کپچا ◂ {}\n⚠️ سقف اخطار ◂ {}\n🌙 قفل خودکار ◂ {}\n📢 عضویت اجباری ◂ {}",
        if g.locks.is_empty() {
            "ندارد".into()
        } else {
            list(g.locks.iter())
        },
        state(g.greet),
        state(!g.reports_off),
        state(g.captcha),
        if g.limit == 0 { 3 } else { g.limit },
        night,
        if g.channel.is_empty() {
            "خاموش"
        } else {
            &g.channel
        }
    )
}
fn menu(api: &impl Api, m: &V, g: &Group, page: &str, edit: bool) -> Res<()> {
    let mut rows = vec![];
    let title = match page {
        "home" => {
            rows.push(vec![
                button("🔐 قفل‌ها", "ui:locks0"),
                button("👥 فهرست‌ها", "ui:lists"),
            ]);
            rows.push(vec![
                button("⚙️ تنظیمات", "ui:options"),
                button("📖 راهنما", "ui:manual"),
            ]);
            rows.push(vec![button("بستن ✕", "ui:close")]);
            format!(
                "مدیریت گروه «{}»\n\nکدوم بخش رو باز کنم؟",
                s(&m["chat"]["title"])
            )
        }
        "locks0" | "locks1" => {
            let first = page == "locks0";
            let n = LOCKS.len().div_ceil(2);
            let slice = if first { &LOCKS[..n] } else { &LOCKS[n..] };
            for row in slice.chunks(2) {
                rows.push(
                    row.iter()
                        .map(|k| {
                            button(
                                &format!("{} {k}", if g.locks.contains(*k) { "🔒" } else { "🔓" }),
                                &format!("toggle:{k}"),
                            )
                        })
                        .collect(),
                );
            }
            rows.push(vec![
                if first {
                    button("صفحه بعد ◀", "ui:locks1")
                } else {
                    button("▶ صفحه قبل", "ui:locks0")
                },
                button("برگشت", "ui:home"),
            ]);
            format!(
                "🔐 قفل‌های گروه  •  {} از ۲\nبرای تغییر وضعیت روی هر قفل بزن.",
                if first { "۱" } else { "۲" }
            )
        }
        "options" => {
            for (label, key, val) in [
                ("خوشامد", "greet", g.greet),
                ("گزارش", "reports", !g.reports_off),
                ("کپچا", "captcha", g.captcha),
            ] {
                rows.push(vec![button(
                    &format!("{label}  •  {}", state(val)),
                    &format!("opt:{key}"),
                )])
            }
            rows.push(vec![button("برگشت", "ui:home")]);
            summary(g)
        }
        "lists" => {
            rows.push(vec![
                button("مدیران ربات", "ui:mods"),
                button("ویژه", "ui:vip"),
            ]);
            rows.push(vec![button("مسدود", "ui:bans"), button("سکوت", "ui:mutes")]);
            rows.push(vec![
                button("اخطارها", "ui:warns"),
                button("فیلترها", "ui:filters"),
            ]);
            rows.push(vec![button("برگشت", "ui:home")]);
            "👥 کدوم فهرست رو نشون بدم؟".into()
        }
        "mods" | "vip" | "bans" | "mutes" | "filters" | "warns" => {
            rows.push(vec![button("برگشت", "ui:lists")]);
            let (label, items) = match page {
                "mods" => ("مدیران ربات", list(g.mods.iter())),
                "vip" => ("اعضای ویژه", list(g.vip.iter())),
                "bans" => ("مسدودها", list(g.banned.iter())),
                "mutes" => (
                    "سکوت",
                    list(
                        g.muted
                            .iter()
                            .filter(|(_, t)| **t == 0 || **t > now())
                            .map(|(x, _)| x),
                    ),
                ),
                "filters" => ("فیلترها", list(g.filters.iter())),
                _ => (
                    "اخطارها",
                    list(g.warn.iter().map(|(x, n)| format!("{x} ({n})"))),
                ),
            };
            format!("▫️ {label}\n\n{items}")
        }
        "help" | "manual" => {
            for pair in [
                [("👮 مدیریت", "mod"), ("🔐 قفل‌ها", "lock")],
                [("🌷 خوشامد", "welcome"), ("🚩 گزارش", "report")],
                [("🎨 استیکر", "sticker"), ("🎲 سرگرمی", "fun")],
                [("💬 بگوو", "echo"), ("📋 همه دستورها", "all")],
            ] {
                rows.push(
                    pair.iter()
                        .map(|(t, k)| button(t, &format!("{page}:{k}")))
                        .collect(),
                );
            }
            if page == "manual" {
                rows.push(vec![button("برگشت", "ui:home")])
            }
            "📖 راهنمای دستورات\n\nموضوع رو انتخاب کن تا مثال‌هاش رو ببینی.".into()
        }
        "close" => "پنل بسته شد ✅".into(),
        _ => {
            let (section, k) = page.split_once(':').ok_or("گزینه نامعتبر")?;
            rows.push(vec![button("برگشت", &format!("ui:{section}"))]);
            match k{
                "mod"=>"👮 مدیریت\nفقط سازنده • تنظیم ادمین، حذف ادمین\nلیست ادمین‌های ربات\nروی پیام عضو ریپلای کن و یکی از این‌ها رو بفرست\nسکوت ۱۵ • لغو سکوت • اخطار • کسر اخطار • بن • رفع مسدودیت\n\nبرای دیدن مدیرها بنویس «لیست ادمین‌ها».",
                "lock"=>"🔐 قفل‌ها\n«قفل لینک» برای بستن، «بازکردن لینک» برای باز کردن.\nبا «لیست قفل‌ها» همه گزینه‌ها رو ببین.",
                "welcome"=>"🌷 خوشامد\nمثال\nتنظیم خوشامد سلام FIRST_NAME به GAP_NAME خوش اومدی 🌹\nبرای پیام تصویری، روی عکس ریپلای کن و بنویس «تنظیم خوشامد».",
                "report"=>"🚩 گزارش\nروی پیام ریپلای کن و بنویس «گزارش» یا «گزارش تبلیغات». ادمین‌های غیرناشناس در یک پیام تگ می‌شن.",
                "sticker"=>"🎨 استیکر\nروی عکس بنویس «عکس به استیکر». روی استیکر ثابت بنویس «استیکر به عکس».\n«پک من» لینک پک رو می‌ده. هرکس لینک رو داشته باشه می‌تونه پک رو ببینه.",
                "echo"=>"💬 برای مدیرها و اعضای ویژه\n«بگوو سلام» رو بفرست تا پیام رو از طرف ربات بفرستم و دستور رو پاک کنم.\nبا «بگو سلام» دستور می‌مونه. اگه ریپلای کنی جواب به همون پیام می‌ره.",
                "fun"=>"🎲 توی گروه یکی رو بفرست\nتاس • فوتبال • بسکتبال • دارت • بولینگ • جوک",
                "all"=>HELP,_=>return Ok(())
            }.into()
        }
    };
    respond(api, m, &title, rows, edit, false)
}
fn mention_label(user: &V, target: i64) -> String {
    let first = s(&user["first_name"]).trim();
    let label = if first.is_empty() {
        target.to_string()
    } else {
        escape(first)
    };
    format!(r#"<a href="tg://user?id={target}">{label}</a>"#)
}
fn member_result(api: &impl Api, m: &V, target: i64, action: &str) -> Res<()> {
    let from = &m["reply_to_message"]["from"];
    let fetched;
    let user = if id(&from["id"]) == target && !s(&from["first_name"]).is_empty() {
        from
    } else {
        fetched = api.member(id(&m["chat"]["id"]), target).unwrap_or(V::Null);
        &fetched["user"]
    };
    respond(
        api,
        m,
        &format!("› کاربر ( {} )\n\n›› {action}", mention_label(user, target)),
        vec![],
        false,
        true,
    )
}
fn duration_text(n: i64) -> String {
    [
        (n / 1440, "روز"),
        (n % 1440 / 60, "ساعت"),
        (n % 60, "دقیقه"),
    ]
    .iter()
    .filter(|(v, _)| *v > 0)
    .map(|(v, k)| format!("{v} {k}"))
    .collect::<Vec<_>>()
    .join(" و ")
}
fn fa_digits(t: String) -> String {
    t.chars()
        .map(|ch| {
            if ch.is_ascii_digit() {
                char::from_u32(0x06f0 + ch as u32 - 48).unwrap()
            } else {
                ch
            }
        })
        .collect()
}
fn tehran_date(time: i64) -> String {
    let local = time + 12600;
    let days = local.div_euclid(86400);
    let weekday = [
        "پنجشنبه",
        "جمعه",
        "شنبه",
        "یکشنبه",
        "دوشنبه",
        "سه‌شنبه",
        "چهارشنبه",
    ][days.rem_euclid(7) as usize];
    // 1400-01-01 corresponds to 2021-03-21. Use the contemporary 33-year Jalali cycle.
    let mut day = days - 18707;
    let mut year = 1400 + 33 * day.div_euclid(12053);
    day = day.rem_euclid(12053);
    loop {
        let len = if matches!(year % 33, 1 | 5 | 9 | 13 | 17 | 22 | 26 | 30) {
            366
        } else {
            365
        };
        if day < len {
            break;
        }
        day -= len;
        year += 1;
    }
    let (month, d) = if day < 186 {
        (day / 31, day % 31)
    } else {
        (6 + (day - 186) / 30, (day - 186) % 30)
    };
    let month = [
        "فروردین",
        "اردیبهشت",
        "خرداد",
        "تیر",
        "مرداد",
        "شهریور",
        "مهر",
        "آبان",
        "آذر",
        "دی",
        "بهمن",
        "اسفند",
    ][month as usize];
    fa_digits(format!(
        "✅ ساعت: ( {:02}:{:02} )\n✅ تاریخ: ( {weekday} {} {month} {year} )",
        local / 3600 % 24,
        local / 60 % 60,
        d + 1
    ))
}
fn alias(input: &str) -> String {
    for (from, to) in [
        ("تنظیم ادمین", "تنظیم مدیر"),
        ("افزودن ادمین", "تنظیم مدیر"),
        ("حذف ادمین", "حذف مدیر"),
        ("عزل ادمین", "حذف مدیر"),
        ("لیست ادمین های ربات", "لیست مدیران ربات"),
        ("لیست ادمین ربات", "لیست مدیران ربات"),
        ("میوت", "سکوت"),
        ("حذف میوت", "حذف سکوت"),
        ("لغو میوت", "حذف سکوت"),
        ("افزودن مدیر", "تنظیم مدیر"),
        ("عزل مدیر", "حذف مدیر"),
        ("غزل مدیر", "حذف مدیر"),
        ("افزودن ویژه", "تنظیم ویژه"),
        ("عزل ویژه", "حذف ویژه"),
        ("رفع مسدودیت", "حذف بن"),
        ("رفع بن", "حذف بن"),
        ("لغو سکوت", "حذف سکوت"),
        ("رفع سکوت", "حذف سکوت"),
        ("کسر اخطار", "کسر"),
        ("لیست کاربران مدیر", "لیست مدیران ربات"),
        ("لیست کاربران ویژه", "لیست ویژه"),
        ("عزل کاربران مدیر", "پاکسازی لیست مدیران"),
        ("عزل کاربران ویژه", "پاکسازی لیست ویژه"),
        ("تنظیم خوشامدگویی", "تنظیم خوشامد"),
        ("تنظیم خوش آمد", "تنظیم خوشامد"),
        ("رفع فیلتر", "حذف فیلتر"),
        ("پاکسازی لیست فیلتر", "پاکسازی فیلتر"),
        ("پاکسازی لیست اخطار", "پاکسازی اخطار"),
        ("بازکردن", "باز کردن"),
    ] {
        if input == from {
            return to.into();
        }
        if let Some(t) = input.strip_prefix(from).and_then(|v| v.strip_prefix(' ')) {
            return format!("{to} {t}");
        }
    }
    input.into()
}
fn lock_name(k: &str) -> &str {
    match k {
        "همگانی" => "گروه",
        "تگ" => "آیدی",
        "اد ربات" => "ربات",
        "مکان" => "موقعیت",
        "هایپر لینک" => "هایپر",
        "ویدیو" | "ویدئو" => "فیلم",
        "یوزرنیم" | "ایدی" => "آیدی",
        "موزیک" => "صوت",
        "فروارد" => "فوروارد",
        "لوکیشن" => "موقعیت",
        "بازی تلگرامی" => "بازی",
        "ریپلی" => "ریپلای",
        _ => k,
    }
}
fn escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn report(api: &impl Api, g: &mut Group, m: &V, reason: &str, time: i64) -> Res<()> {
    let c = id(&m["chat"]["id"]);
    let u = id(&m["from"]["id"]);
    let target = id(&m["reply_to_message"]["message_id"]);
    if g.reports_off {
        return api.say(c, "گزارش در این گروه غیرفعال است.");
    }
    g.reported.retain(|_, until| *until > time);
    g.reporters.retain(|_, until| *until > time);
    if g.reporters.contains_key(&u)
        || (target > 0 && g.reported.contains_key(&target))
        || g.next_report > time
    {
        return Ok(());
    }
    let Ok(rows) = api.call("getChatAdministrators", json!({"chat_id":c})) else {
        return api.say(c, "دریافت فهرست مدیران ممکن نشد.");
    };
    let mut seen = Set::new();
    let mut tags = Vec::new();
    for row in rows.as_array().into_iter().flatten() {
        let user = &row["user"];
        let x = id(&user["id"]);
        if x <= 0 || user["is_bot"] == true || row["is_anonymous"] == true || !seen.insert(x) {
            continue;
        }
        tags.push(format!(r#"<a href="tg://user?id={x}">{}</a>"#, '\u{2063}'));
    }
    if tags.is_empty() {
        return api.say(c, "ادمین غیرناشناس برای تگ پیدا نشد.");
    }
    let mut body = format!("گزارش شما برای مدیران گروه ارسال شد{}.", tags.concat());
    if !reason.is_empty() {
        body.push_str(&format!(
            "\nتوضیح کاربر: {}",
            escape(&reason.chars().take(180).collect::<String>())
        ))
    }
    let mut p = json!({"chat_id":c,"parse_mode":"HTML","text":body,"link_preview_options":{"is_disabled":true},"reply_parameters":{"message_id":if target>0{target}else{id(&m["message_id"])}}});
    p["reply_markup"] =
        json!({"inline_keyboard":[[{"text":"✅ رسیدگی شد","callback_data":"resolve"}]]});
    if m["is_topic_message"] == true {
        p["message_thread_id"] = m["message_thread_id"].clone()
    }
    api.call("sendMessage", p)?;
    g.reporters.insert(u, time + 60);
    if target > 0 {
        g.reported.insert(target, time + 300);
    }
    g.next_report = time + 10;
    Ok(())
}
fn welcome_text(w: &str, g: &Group, m: &V, member: &V, name: &str, time: i64) -> String {
    let x = id(&member["id"]);
    let c = id(&m["chat"]["id"]);
    let local = time + 12600;
    let mut days = local / 86400;
    let mut year = 1970;
    let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    while days >= 365 + i64::from(leap(year)) {
        days -= 365 + i64::from(leap(year));
        year += 1;
    }
    let mut month = 1;
    for n in [
        31,
        28 + i64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < n {
            break;
        }
        days -= n;
        month += 1;
    }
    let day = days + 1;
    let role = if g.mods.contains(&x) {
        "مدیر ربات"
    } else if g.vip.contains(&x) {
        "ویژه"
    } else {
        "عضو"
    };
    let fields = [
        ("FIRST_NAME", s(&member["first_name"])),
        ("LAST_NAME", s(&member["last_name"])),
        ("USERNAME", s(&member["username"])),
        ("USERID", &x.to_string()),
        ("CHATID", &c.to_string()),
        ("GAP_NAME", s(&m["chat"]["title"])),
        ("BOTUSER", name),
        ("PERSON", role),
        (
            "TIME",
            &format!("{:02}:{:02}", local / 3600 % 24, local / 60 % 60),
        ),
        ("DATE", &format!("{year}-{month:02}-{day:02}")),
        ("YEAR", &year.to_string()),
        ("MONTH", &format!("{month:02}")),
        ("DAY", &format!("{day:02}")),
        ("firstname", s(&member["first_name"])),
        ("lastname", s(&member["last_name"])),
        ("groupname", s(&m["chat"]["title"])),
        ("userid", &x.to_string()),
        ("tag", s(&member["username"])),
        ("grouprules", &g.rules),
        ("grouplink", &g.link),
    ];
    let mut rest = w;
    let mut out = String::new();
    while !rest.is_empty() {
        if let Some((key, value)) = fields.iter().find(|(k, _)| rest.starts_with(*k)) {
            out.push_str(value);
            rest = &rest[key.len()..];
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

fn default_welcome_enabled() -> bool {
    true
}
fn send_welcome(
    api: &impl Api,
    g: &Group,
    m: &V,
    member: &V,
    name: &str,
    time: i64,
) -> Res<&'static str> {
    let c = id(&m["chat"]["id"]);
    let x = id(&member["id"]);
    let first = s(&member["first_name"]);
    let title = s(&m["chat"]["title"]);
    let icon = if (x + time) % 2 == 0 {
        "🌷"
    } else {
        "❤️"
    };
    let when = tehran_date(time);
    let standard = format!("سلام {first} عزیز\nبه گروه {title} خوش آمدی {icon}\n\n{when}");
    let text = if g.welcome.trim().is_empty() {
        standard.clone()
    } else {
        welcome_text(&g.welcome, g, m, member, name, time)
    };
    if let Some((method, param, file)) = &g.media {
        let mut p = json!({"chat_id":c});
        p[param.as_str()] = json!(file);
        if param != "sticker" {
            p["caption"] = json!(text.chars().take(1000).collect::<String>())
        }
        if api.call(method, p).is_ok() {
            return Ok("رسانه ارسال شد");
        }
    } else if g.welcome.trim().is_empty() {
        let html = format!(
            "سلام {} عزیز\nبه گروه <b>{}</b> خوش آمدی {icon}\n\n{when}",
            mention_label(member, x),
            escape(title)
        );
        if api
            .call(
                "sendMessage",
                json!({"chat_id":c,"parse_mode":"HTML","text":html}),
            )
            .is_ok()
        {
            return Ok("خوشامد ارسال شد");
        }
    } else if !text.trim().is_empty() && api.say(c, &text).is_ok() {
        return Ok("متن سفارشی ارسال شد");
    }
    let fallback = if g.media.is_some() && !text.trim().is_empty() {
        &text
    } else {
        &standard
    };
    api.say(c, fallback)?;
    Ok("متن ساده جایگزین شد")
}
fn welcome_status(api: &impl Api, g: &Group, c: i64, bot: i64) -> String {
    let access = match api.member(c, bot) {
        Ok(ref me) if admin(me) => "ربات ادمین است ✅",
        Ok(_) => "⚠️ ربات را ادمین کن تا رویداد عضویت را دریافت کند.",
        Err(_) => "بررسی دسترسی ربات ناموفق بود.",
    };
    let last = match g.last_join {
        None => "از شروع سرویس ورودی ثبت نشده".to_string(),
        Some((at, result)) => format!("{} ثانیه پیش • {result}", (now() - at).max(0)),
    };
    format!(
        "🌷 خوشامد {} است\n{access}\nآخرین ورود عضو • {last}",
        state(g.greet)
    )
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
    let addressed;
    if text.starts_with('/') {
        let (head, tail) = cmd.split_once(' ').unwrap_or((cmd, ""));
        if let Some((a, b)) = head.split_once('@') {
            if !b.eq_ignore_ascii_case(name) {
                cmd = ""
            } else if tail.is_empty() {
                cmd = a
            } else {
                addressed = format!("{a} {tail}");
                cmd = &addressed;
            }
        }
    }
    let say = |t: &str| respond(api, m, t, vec![], false, false);
    if click && (cmd == "ui:help" || cmd.starts_with("ui:help:") || cmd.starts_with("help:")) {
        api.call("answerCallbackQuery", json!({"callback_query_id":cb["id"]}))?;
        return menu(api, m, g, cmd.strip_prefix("ui:").unwrap_or(cmd), true);
    }
    if c > 0 {
        if edit || click {
            return Ok(());
        }
        if let Some(result) = conversion(api, m, cmd) {
            return result;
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
        if cmd == "start" && !g.welcome.is_empty() {
            return say(&g.welcome);
        }
        return menu(api, m, g, "help", false);
    }
    let time = now();
    if service && mid > 0 && g.locks.contains("پیام سیستمی") {
        api.delete(c, mid).ok();
    }
    if !service && !edit && !click && mid > 0 {
        g.recent.push_back((
            mid,
            id(&m["message_thread_id"]),
            m["date"].as_i64().unwrap_or(time),
        ));
        if g.recent.len() > 500 {
            g.recent.pop_front();
        }
    }
    if let Some(left) = m["left_chat_member"]["id"].as_i64() {
        g.joins.remove(&left);
        if left == OWNER || g.vip_delegate_grantor == Some(left) {
            g.vip_delegate_grantor = None;
        }
        g.mods.remove(&left);
        g.vip.remove(&left);
        g.pending.remove(&left);
        return Ok(());
    }
    if let Some(users) = m["new_chat_members"].as_array() {
        g.joins.retain(|_, t| time - *t < 60);
        for member in users {
            let x = id(&member["id"]);
            if member["is_bot"] == true
                && x != bot
                && g.locks.contains("ربات")
                && !g.joins.contains_key(&x)
            {
                g.joins.insert(x, time);
                if !admin(&api.member(c, x)?) {
                    api.call(
                        "unbanChatMember",
                        json!({"chat_id":c,"user_id":x,"only_if_banned":false}),
                    )?;
                }
                continue;
            }
            if member["is_bot"] == true || g.joins.contains_key(&x) {
                continue;
            }
            if g.greet {
                match send_welcome(api, g, m, member, name, time) {
                    Ok(result) => {
                        g.joins.insert(x, time);
                        g.last_join = Some((time, result));
                    }
                    Err(err) => {
                        g.last_join = Some((time, err));
                        eprintln!(
                            "welcome failed chat={c} source={} {err}",
                            if mid > 0 { "message" } else { "chat_member" }
                        );
                    }
                }
            } else {
                g.last_join = Some((time, "خوشامد خاموش بود"));
                g.joins.insert(x, time);
            }
            if g.captcha
                && !g.protected(x)
                && !g.pending.get(&x).is_some_and(|(_, until)| *until > time)
            {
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
        if cmd.starts_with("ui:")
            || cmd.starts_with("manual:")
            || cmd.starts_with("toggle:")
            || cmd.starts_with("opt:")
        {
            let actor = api.member(c, u)?;
            if !(allowed(&actor, "can_delete_messages") || (g.mods.contains(&u) && present(&actor)))
            {
                return answer("این پنل مخصوص مدیرهای گروهه.");
            }
            if cmd.starts_with("ui:") || cmd.starts_with("manual:") {
                api.call("answerCallbackQuery", json!({"callback_query_id":cb["id"]}))?;
                return menu(api, m, g, cmd.strip_prefix("ui:").unwrap_or(cmd), true);
            }
        }
        if cmd == "resolve" {
            let actor = api.member(c, u)?;
            if !admin(&actor) && !(g.mods.contains(&u) && present(&actor)) {
                return answer("فقط مدیران");
            }
            answer("گزارش بسته شد")?;
            api.call("editMessageText",json!({"chat_id":c,"message_id":mid,"text":"✅ مدیر گروه به این گزارش رسیدگی کرد.","reply_markup":{"inline_keyboard":[]}}))?;
            return Ok(());
        }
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
        if cmd.starts_with("opt:") {
            match cmd {
                "opt:greet" => g.greet = !g.greet,
                "opt:reports" => g.reports_off = !g.reports_off,
                "opt:captcha" => {
                    g.captcha = !g.captcha;
                    if !g.captcha {
                        g.pending.clear()
                    }
                }
                _ => return answer("نامعتبر"),
            }
            answer("ذخیره شد")?;
            return menu(api, m, g, "options", true);
        }
        if let Some(k) = cmd.strip_prefix("toggle:") {
            if LOCKS.contains(&k) {
                if !g.locks.remove(k) {
                    g.locks.insert(k.into());
                }
                answer(&format!(
                    "{k} {}",
                    if g.locks.contains(k) {
                        "قفل شد 🔒"
                    } else {
                        "باز شد 🔓"
                    }
                ))?;
                return menu(
                    api,
                    m,
                    g,
                    if LOCKS[..LOCKS.len().div_ceil(2)].contains(&k) {
                        "locks0"
                    } else {
                        "locks1"
                    },
                    true,
                );
            }
        }
        return answer("دسترسی ندارید");
    }
    let reply = &m["reply_to_message"];
    let rid = id(&reply["from"]["id"]);
    let rmid = id(&reply["message_id"]);
    let prefix = format!("@{name} ");
    if let Some(rest) = cmd.strip_prefix(&prefix) {
        cmd = rest
    }
    let rewritten = alias(cmd);
    cmd = &rewritten;
    let compact = cmd.split_whitespace().collect::<Vec<_>>().join(" ");
    let mention = format!("@{name}");
    let query = compact
        .split_once(' ')
        .filter(|(a, _)| a.eq_ignore_ascii_case(&mention))
        .map_or(compact.as_str(), |(_, b)| b);
    let query = query.trim_end_matches(['؟', '?', '!', '،']).trim_end();
    if query == "وضعیت مدیریت ویژه" {
        return say(&if g.vip_delegate_grantor.is_some() {
            format!("مدیریت ویژه برای حساب {OWNER} فعال است. فقط سازنده می‌تواند آن را لغو کند.")
        } else {
            "مدیریت ویژه برای حساب پشتیبان غیرفعال است.".into()
        });
    }
    let controls = [
        "فعال کردن مدیریت ویژه",
        "لغو مدیریت ویژه",
        "لینک موقت",
        "لینک یکبار مصرف",
        "آمار فعالان",
        "تگ فعالان",
        "تایمر",
        "طول پیام",
        "لقب",
        "هایپر",
        "رفع سکوت ها",
        "بگو",
        "بگوو",
        "کپی",
        "تکرار",
        "say",
        "کسر",
        "گزارش",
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
    let bad_length = g
        .length
        .is_some_and(|(a, b)| !text.is_empty() && !(a..=b).contains(&text.chars().count()));
    let fast = !edit && g.slow > 0 && g.last.get(&u).is_some_and(|t| time - t < g.slow);
    let violation =
        flood || fast || bad_length || g.pending.contains_key(&u) || g.blocked(m, &text, time);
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
    if g.slow > 0 {
        g.last.retain(|_, t| time - *t < g.slow);
        g.last.insert(u, time);
    }
    *g.activity.entry(u).or_default() += 1;
    if let Some(result) = conversion(api, m, query) {
        return result;
    }
    if query == "آمار من" || query == "آمار کاربر" {
        let x = if rid > 0 { rid } else { u };
        return say(&format!(
            "شناسه {x} • تعداد پیام از شروع سرویس {} • اخطار {}",
            g.activity.get(&x).copied().unwrap_or(0),
            g.warn.get(&x).copied().unwrap_or(0)
        ));
    }
    if query == "لیست قفل ها" || query == "قفل ها" {
        return say(&list(LOCKS.iter()));
    }
    if query == "راهنمای قفل ها" {
        return say(&format!("قفل لینک • بازکردن لینک\n{}", list(LOCKS.iter())));
    }
    if query == "راهنمای گزارش" {
        return say("روی پیام موردنظر ریپلای کن و بنویس گزارش یا گزارش همراه توضیح.");
    }
    if matches!(query, "تاس" | "دارت" | "بسکتبال" | "فوتبال" | "بولینگ") {
        let icon = match query {
            "دارت" => "🎯",
            "بسکتبال" => "🏀",
            "فوتبال" => "⚽",
            "بولینگ" => "🎳",
            _ => "🎲",
        };
        api.call("sendDice", json!({"chat_id":c,"emoji":icon}))?;
        return Ok(());
    }
    if !matches!(query, "گزارش روشن" | "گزارش خاموش") {
        let (word, reason) = query.split_once(' ').unwrap_or((query, ""));
        if matches!(word, "گزارش" | "ریپورت" | "report" | "گزارشات") || query == "تگ ادمین ها"
        {
            return report(api, g, m, reason, time);
        }
    }
    if query == "وضعیت من" || query == "اخطارهای من" {
        return say(&format!(
            "شناسه {u} • اخطار {} از {}",
            g.warn.get(&u).copied().unwrap_or(0),
            if g.limit == 0 { 3 } else { g.limit }
        ));
    }
    if query == "آمار گروه" || query == "تعداد اعضا" {
        let n = api.call("getChatMemberCount", json!({"chat_id":c}))?;
        return say(&format!(
            "👥 اعضا {n}\nقفل‌های فعال {} • فیلترها {}",
            g.locks.len(),
            g.filters.len()
        ));
    }
    if query == "جوک" {
        let jokes = [
            "به ربات گفتم خودت رو جای من بذار، منو از گروه حذف کرد! 😅",
            "به اینترنت گفتم یه لحظه صبر کن، از اون روز داره لود می‌شه!",
            "گفتند آدم باید روی پای خودش بایسته، صندلی‌مو بردن!",
        ];
        return say(jokes[time as usize % jokes.len()]);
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
                | "دیجی جان"
                | "ربات جان"
                | "دیجی هستی"
                | "دیجی آنی"
        )
    {
        let variants = [
            "بگو گلم",
            "ها",
            "نمه",
            "بگوشم",
            "اینجام",
            "صدام نکن",
            "منی چاغیر",
        ];
        return say(variants[(mid.unsigned_abs() ^ time as u64) as usize % variants.len()]);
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
        let mut lines = vec![format!(
            "👥 ادمین‌های «{}»\n",
            escape(s(&m["chat"]["title"]))
        )];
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
                    lines.push(format!("{}. {label} ناشناس", lines.len()));
                    continue;
                }
                let user = &row["user"];
                let full = format!("{} {}", s(&user["first_name"]), s(&user["last_name"]))
                    .replace(['\r', '\n'], " ");
                let tag = s(&user["username"]);
                let x = id(&user["id"]);
                let who = if full.trim().is_empty() {
                    x.to_string()
                } else {
                    escape(full.trim())
                };
                let tag = if tag.is_empty() {
                    String::new()
                } else {
                    format!(" • @{}", escape(tag))
                };
                let icon = if role == "creator" { "👑" } else { "▫️" };
                lines.push(format!(
                    "{icon} <a href=\"tg://user?id={x}\">{who}</a>{tag} • <code>{x}</code>"
                ));
            }
        }
        if lines.len() == 1 {
            lines.push("مدیر انسانی پیدا نشد.".into());
        }
        if !g.mods.is_empty() {
            lines.push(format!("مدیران داخلی ربات\n{}", list(g.mods.iter())));
        }
        let mut chunk = String::new();
        for line in lines {
            if chunk.len() + line.len() > 3750 {
                respond(api, m, &chunk, vec![], false, true)?;
                chunk.clear()
            }
            chunk.push_str(&line);
            chunk.push('\n');
        }
        return respond(api, m, &chunk, vec![], false, true);
    }
    if matches!(
        query,
        "وضعیت خوشامد" | "وضعیت خوش آمد" | "خوشامد" | "welcomestatus"
    ) {
        return say(&welcome_status(api, g, c, bot));
    }
    if matches!(
        query,
        "welcome"
            | "welcome on"
            | "فعال سازی خوشامد"
            | "تست خوشامد"
            | "تست خوش آمد"
            | "welcometest"
            | "خوشامد روشن"
            | "خوشامد خاموش"
            | "خوش آمد روشن"
            | "خوش آمد خاموش"
            | "خوشامدگویی روشن"
            | "خوشامدگویی خاموش"
            | "خوش آمدگویی روشن"
            | "خوش آمدگویی خاموش"
            | "welcome off"
    ) {
        let actor = api.member(c, u)?;
        if !(allowed(&actor, "can_delete_messages") || (g.mods.contains(&u) && present(&actor))) {
            return say("فقط سازنده یا مدیر دارای مجوز حذف پیام می‌تواند خوشامد را تنظیم کند.");
        }
        if query.starts_with("تست") || query == "welcometest" || query == "welcome" {
            if query == "welcome" {
                g.greet = true;
            }
            let status = welcome_status(api, g, c, bot);
            let result = send_welcome(api, g, m, &m["from"], name, time).unwrap_or_else(|err| err);
            return say(&format!("{status}\nآزمایش ارسال • {result}"));
        }
        g.greet = !(query.ends_with("خاموش") || query == "welcome off");
        return say(&format!("🌷 خوشامدگویی {} شد.", state(g.greet)));
    }
    match cmd {
        "start" | "help" | "راهنما" => return menu(api, m, g, "help", false),
        "ping" | "پینگ" | "آنی" => return say("آنلاینم ✅"),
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
        "تنظیمات" | "settings" => return say(&summary(g)),
        "info" | "اطلاعات" | "اطلاعات کاربر" | "مشخصات" => {
            let x = if rid > 0 { rid } else { u };
            let role = api.member(c, x)?;
            let label = if role["status"] == "creator" {
                "مالک"
            } else if admin(&role) {
                "ادمین"
            } else if g.mods.contains(&x) {
                "مدیر ربات"
            } else if g.vip.contains(&x) {
                "ویژه"
            } else {
                "عضو"
            };
            return say(&format!(
                "👤 شناسه ◂ {x}\nسمت ◂ {label}\nاخطار ◂ {}\nپیام از شروع سرویس ◂ {}",
                g.warn.get(&x).copied().unwrap_or(0),
                g.activity.get(&x).copied().unwrap_or(0)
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
    if matches!(cmd, "فعال کردن مدیریت ویژه" | "لغو مدیریت ویژه") {
        if !creator {
            return say("فقط سازندهٔ گروه می‌تواند این مجوز را تغییر دهد.");
        }
        if cmd == "لغو مدیریت ویژه" {
            g.vip_delegate_grantor = None;
            return say("مجوز مدیریت ویژه لغو شد.");
        }
        if rid != OWNER {
            return say(&format!(
                "برای فعال‌سازی فقط روی پیام حساب {OWNER} ریپلای کنید."
            ));
        }
        if !present(&api.member(c, OWNER)?) {
            return say("این حساب عضو گروه نیست.");
        }
        g.vip_delegate_grantor = Some(u);
        return member_result(
            api,
            m,
            OWNER,
            "با تأیید سازنده فقط مجوز تنظیم و حذف کاربران ویژه را گرفت.",
        );
    }
    let vip_cmd = ["تنظیم ویژه", "حذف ویژه"]
        .iter()
        .any(|v| cmd == *v || cmd.strip_prefix(v).is_some_and(|s| s.starts_with(' ')));
    let mut vip_delegate = false;
    if u == OWNER && vip_cmd && present(&actor) {
        if let Some(grantor) = g.vip_delegate_grantor {
            if api.member(c, grantor)?["status"] == "creator" {
                vip_delegate = true
            } else {
                g.vip_delegate_grantor = None;
            }
        }
    }
    let echo = matches!(
        cmd.split_once(' ').map_or(cmd, |(a, _)| a),
        "بگو" | "بگوو" | "say"
    );
    if !admin(&actor)
        && !delegated
        && !vip_delegate
        && !(echo && g.vip.contains(&u) && present(&actor))
    {
        return Ok(());
    }
    let can = |right: &str| delegated || allowed(&actor, right);
    let done = || {
        let result = match cmd {
            "گزارش روشن" => "گزارش به ادمین‌ها فعال شد.",
            "گزارش خاموش" => "گزارش به ادمین‌ها غیرفعال شد.",
            "کپچا روشن" => "تأیید ورود اعضای جدید فعال شد.",
            "کپچا خاموش" => "تأیید ورود اعضای جدید خاموش شد.",
            "تنظیم خوشامد" => "پیام خوشامد ذخیره و فعال شد.",
            "حذف خوشامد" => "متن خوشامد به حالت پیش‌فرض برگشت.",
            "سنجاق" | "pin" | "سنجاق خاموش" => "پیام سنجاق شد.",
            "حذف سنجاق" | "unpin" => "سنجاق پیام برداشته شد.",
            "قفل های ضروری" | "قفل ضروری" | "قفل های اصلی" => {
                "قفل‌های ضروری فعال شدن."
            }
            _ if cmd.starts_with("پاکسازی ") => "فهرست پاک شد.",
            _ if cmd.starts_with("تایمر ") => "فاصلهٔ بین پیام‌ها تنظیم شد.",
            _ if cmd.starts_with("لقب ") => "لقب مدیر ثبت شد.",
            _ if cmd.starts_with("طول پیام ") => "محدودیت طول پیام به‌روز شد.",
            _ => "تغییرات گروه ذخیره شد.",
        };
        say(&format!("✅ {result}"))
    };
    let denied = || say("مجوز کافی ندارید.");

    if matches!(cmd, "گزارش روشن" | "گزارش خاموش") {
        if !can("can_delete_messages") {
            return denied();
        }
        g.reports_off = cmd.ends_with("خاموش");
        return done();
    }
    if matches!(cmd, "لیست پاسخ" | "لیست پاسخ ها") {
        return say(&list(g.answers.keys()));
    }
    if matches!(cmd, "لیست اخطارها" | "لیست اخطار") {
        return say(&list(g.warn.iter().map(|(x, n)| format!("{x} • {n}"))));
    }
    if matches!(cmd, "قفل های ضروری" | "قفل ضروری" | "قفل های اصلی") {
        if !can("can_delete_messages") {
            return denied();
        }
        for k in [
            "لینک",
            "رگبار",
            "فوروارد",
            "هایپر",
            "دکمه شیشه ای",
            "اپلیکیشن",
        ] {
            g.locks.insert(k.into());
        }
        return done();
    }
    if matches!(
        cmd,
        "پاکسازی بن ها"
            | "پاکسازی لیست بن ها"
            | "پاکسازی سکوت ها"
            | "رفع سکوت ها"
            | "حذف سکوت ها"
    ) {
        if !creator {
            return denied();
        }
        let unban = cmd.contains("بن");
        let targets: Vec<_> = if unban {
            g.banned.iter().copied().collect()
        } else {
            g.muted.keys().copied().collect()
        };
        let permissions = if unban {
            V::Null
        } else {
            api.call("getChat", json!({"chat_id":c}))?["permissions"].clone()
        };
        let mut count = 0;
        for x in targets.iter().take(20) {
            let result = if unban {
                api.call(
                    "unbanChatMember",
                    json!({"chat_id":c,"user_id":x,"only_if_banned":true}),
                )
            } else {
                api.call("restrictChatMember",json!({"chat_id":c,"user_id":x,"permissions":permissions,"use_independent_chat_permissions":true}))
            };
            if result.is_ok() {
                if unban {
                    g.banned.remove(x);
                } else {
                    g.muted.remove(x);
                }
                count += 1;
            }
        }
        return say(&format!(
            "رفع محدودیت {count} نفر • باقی‌مانده {}",
            targets.len() - count
        ));
    }
    if cmd == "لینک موقت" || cmd == "لینک یکبار مصرف" {
        if !allowed(&actor, "can_invite_users") {
            return denied();
        }
        let mut p = json!({"chat_id":c,"expire_date":time+3600});
        if cmd == "لینک یکبار مصرف" {
            p["member_limit"] = json!(1)
        }
        let link = api.call("createChatInviteLink", p)?;
        return say(s(&link["invite_link"]));
    }
    if let Some(arg) = cmd.strip_prefix("تایمر ") {
        if !can("can_delete_messages") {
            return denied();
        }
        let Ok(n @ 0..=3600) = arg.parse::<i64>() else {
            return say("تایمر بین صفر و ۳۶۰۰ ثانیه است.");
        };
        g.slow = n;
        g.last.clear();
        return done();
    }
    if let Some(arg) = cmd.strip_prefix("طول پیام ") {
        if !can("can_delete_messages") {
            return denied();
        }
        let mut it = arg.split_whitespace();
        if let (Some(Ok(a)), Some(Ok(b))) = (
            it.next().map(str::parse::<usize>),
            it.next().map(str::parse::<usize>),
        ) {
            if a <= b && b <= 4096 {
                g.length = if b == 0 { None } else { Some((a, b)) };
                return done();
            }
        }
        return say("مثال • طول پیام ۳ ۵۰۰");
    }
    if cmd == "تنظیم خوشامد" && rmid > 0 {
        if !can("can_delete_messages") {
            return denied();
        }
        for (field, method, param) in [
            ("photo", "sendPhoto", "photo"),
            ("animation", "sendAnimation", "animation"),
            ("video", "sendVideo", "video"),
            ("sticker", "sendSticker", "sticker"),
            ("voice", "sendVoice", "voice"),
            ("audio", "sendAudio", "audio"),
        ] {
            let item = reply[field]
                .as_array()
                .and_then(|a| a.last())
                .unwrap_or(&reply[field]);
            if let Some(file) = item["file_id"].as_str() {
                g.media = Some((method.into(), param.into(), file.to_owned()));
                g.welcome = s(&reply["caption"]).into();
                g.greet = true;
                return done();
            }
        }
        if let Some(t) = reply["text"].as_str() {
            g.welcome = t.into();
            g.media = None;
            g.greet = true;
            return done();
        }
        return say("روی متن، استیکر، عکس، ویدیو، گیف، آهنگ یا ویس ریپلای کنید.");
    }
    if cmd == "حذف خوشامد" {
        if !can("can_delete_messages") {
            return denied();
        }
        g.media = None;
    }
    if cmd == "حذف قفل خودکار" {
        if !can("can_delete_messages") {
            return denied();
        }
        g.night = None;
        return done();
    }
    if matches!(cmd, "آمار فعالان" | "تگ فعالان") {
        let mut users: Vec<_> = g.activity.iter().collect();
        users.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        let lines = users
            .iter()
            .take(10)
            .enumerate()
            .map(|(i, (x, n))| {
                if cmd == "تگ فعالان" {
                    format!(r#"<a href="tg://user?id={x}">نفر {}</a> · {n}"#, i + 1)
                } else {
                    format!("{x} • {n}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        api.call("sendMessage",json!({"chat_id":c,"text":format!("فعال‌ترین اعضا از شروع سرویس\n{lines}"),"parse_mode":"HTML"}))?;
        return Ok(());
    }
    if cmd == "سنجاق خاموش" && rmid > 0 {
        if !allowed(&actor, "can_pin_messages") {
            return denied();
        }
        api.call(
            "pinChatMessage",
            json!({"chat_id":c,"message_id":rmid,"disable_notification":true}),
        )?;
        return done();
    }
    if cmd == "حذف تمام سنجاق ها" {
        if !allowed(&actor, "can_pin_messages") {
            return denied();
        }
        api.call("unpinAllChatMessages", json!({"chat_id":c}))?;
        return done();
    }
    if let Some(arg) = cmd.strip_prefix("لقب ") {
        if !allowed(&actor, "can_promote_members") {
            return denied();
        }
        if rid <= 0 || arg.chars().count() > 16 {
            return say("روی پیام مدیر ریپلای کنید. لقب حداکثر ۱۶ نویسه است.");
        }
        api.call(
            "setChatAdministratorCustomTitle",
            json!({"chat_id":c,"user_id":rid,"custom_title":arg}),
        )?;
        return done();
    }
    if let Some(arg) = cmd.strip_prefix("هایپر ") {
        let Some((title, url)) = arg.split_once('=') else {
            return say("هایپر عنوان=https://example.org");
        };
        if !url.starts_with("https://") || url.contains('"') {
            return say("آدرس معتبر HTTPS وارد کنید.");
        }
        api.call("sendMessage",json!({"chat_id":c,"parse_mode":"HTML","text":format!(r#"<a href="{}">{}</a>"#,escape(url),escape(title))}))?;
        return Ok(());
    }

    if let Some(number) = cmd
        .strip_prefix("حذف ")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if !allowed(&actor, "can_delete_messages") {
            return denied();
        }
        if !(1..=100).contains(&number) {
            return say("تعداد حذف باید از ۱ تا ۱۰۰ باشد.");
        }
        let topic = id(&m["message_thread_id"]);
        let ids: Vec<i64> = g
            .recent
            .iter()
            .rev()
            .filter(|(i, t, d)| *t == topic && *i < mid && time - *d < 172800)
            .take(number)
            .map(|x| x.0)
            .collect();
        if ids.is_empty() {
            return say("پیام قابل حذف در حافظه اخیر این گفتگو نیست.");
        }
        api.call("deleteMessages", json!({"chat_id":c,"message_ids":ids}))?;
        g.recent.retain(|(i, _, _)| !ids.contains(i));
        return say(&format!("درخواست حذف {} پیام پذیرفته شد.", ids.len()));
    }
    let (verb, body) = cmd.split_once(' ').unwrap_or((cmd, ""));
    if matches!(verb, "بگو" | "بگوو" | "تکرار" | "کپی" | "say") {
        if !echo && !can("can_delete_messages") {
            return denied();
        }
        let body = if echo && !text.starts_with('@') {
            s(&m["text"])
                .trim()
                .split_once(char::is_whitespace)
                .map(|(_, v)| v.trim())
                .unwrap_or(body)
        } else {
            body
        };
        let (times, body) = if verb == "تکرار" {
            match body.split_once(' ') {
                Some((n, b)) if matches!(n.parse::<usize>(), Ok(1..=5)) => {
                    (n.parse::<usize>().unwrap(), b)
                }
                _ => return say("مثال • تکرار ۲ سلام (حداکثر ۵ بار)"),
            }
        } else {
            (1, body)
        };
        let mut p = json!({"chat_id":c});
        if m["is_topic_message"] == true {
            p["message_thread_id"] = m["message_thread_id"].clone()
        }
        if body.trim().is_empty() {
            if rmid <= 0 {
                return say("متن بنویسید یا روی پیام یا رسانه ریپلای کنید.");
            }
            p["from_chat_id"] = json!(c);
            p["message_id"] = json!(rmid);
            api.call("copyMessage", p)?;
        } else {
            p["text"] = json!(vec![body; times].join("\n"));
            if rmid > 0 {
                p["reply_parameters"] = json!({"message_id":rmid})
            }
            api.call("sendMessage", p)?;
        }
        if verb == "بگوو" {
            api.delete(c, mid)?
        }
        return Ok(());
    }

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
        ("کسر", "subtract"),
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
        if target == bot && op == "ban" {
            return say("منو بن میکنی😐");
        }
        if target <= 0 || target == bot || !reply["sender_chat"].is_null() {
            return say("روی پیام کاربر ریپلای کنید یا شناسه عددی بدهید.");
        }
        if matches!(op, "mod" | "demod" | "vip" | "unvip") {
            if !creator && !(vip_delegate && matches!(op, "vip" | "unvip")) {
                return denied();
            }
            if !creator && vip_delegate && target == u {
                return denied();
            }
            if matches!(op, "vip" | "mod") {
                let member = api.member(c, target)?;
                if member["status"] == "creator" {
                    return member_result(api, m, target, "در حال حاضر <b>مالک</b> است!");
                }
                if !present(&member) {
                    return say("کاربر عضو گروه نیست.");
                }
            }
            match op {
                "mod" => {
                    if !g.mods.insert(target) {
                        return member_result(api, m, target, "از قبل ادمین ربات است.");
                    }
                }
                "demod" => {
                    if !g.mods.remove(&target) {
                        return member_result(api, m, target, "در لیست ادمین‌های ربات نیست.");
                    }
                }
                "vip" => {
                    g.vip.insert(target);
                }
                _ => {
                    g.vip.remove(&target);
                }
            }
            return member_result(
                api,
                m,
                target,
                match op {
                    "mod" => "به لیست ادمین‌های ربات اضافه شد.",
                    "demod" => "از لیست ادمین‌های ربات حذف شد.",
                    "vip" => "به لیست کاربران ویژه اضافه شد.",
                    _ => "از فهرست ویژه حذف شد.",
                },
            );
        }
        if !can("can_restrict_members") {
            return denied();
        }
        if matches!(op, "ban" | "kick" | "mute" | "warn") {
            let member = api.member(c, target)?;
            if member["status"] == "creator" {
                return member_result(api, m, target, "در حال حاضر <b>مالک</b> است!");
            }
            if admin(&member) {
                return member_result(api, m, target, "در حال حاضر <b>ادمین</b> است!");
            }
            if target == u || g.protected(target) {
                return member_result(api, m, target, "این عملیات برای این کاربر مجاز نیست.");
            }
        }
        let mut p = json!({"chat_id":c,"user_id":target});
        match op {
            "subtract" => {
                if let Some(n) = g.warn.get_mut(&target) {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        g.warn.remove(&target);
                    }
                }
            }
            "clear" => {
                g.warn.remove(&target);
            }
            "warn" | "ban" => {
                if op == "warn" {
                    let max = if g.limit == 0 { 3 } else { g.limit };
                    let n = g.warn.entry(target).or_default();
                    *n += 1;
                    if *n < max {
                        return member_result(api, m, target, &format!("⚠️ اخطار {n} از {max}"));
                    }
                }
                api.call("banChatMember", p)?;
                g.warn.remove(&target);
                g.banned.insert(target);
                return member_result(
                    api,
                    m,
                    target,
                    if op == "warn" {
                        "به سقف اخطار رسید و مسدود شد."
                    } else {
                        "از گروه مسدود شد."
                    },
                );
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
        let action = match op {
            "mute" if rid > 0 && !arg.is_empty() => format!(
                "به مدت [ <b>{}</b> ] سکوت شد !",
                duration_text(arg.parse().unwrap_or_default())
            ),
            "mute" => "🔇 در حالت سکوت قرار گرفت.".into(),
            "unmute" => "از حالت سکوت خارج شد.".into(),
            "kick" => "از گروه اخراج شد.".into(),
            "unban" => "رفع مسدودیت شد.".into(),
            "subtract" => format!(
                "اخطارهای باقی‌مانده ◂ {}",
                g.warn.get(&target).copied().unwrap_or(0)
            ),
            _ => "اخطارهاش پاک شد.".into(),
        };
        return member_result(api, m, target, &action);
    }
    if !can("can_delete_messages") {
        return denied();
    }
    match cmd {
        "پنل" | "panel" | "پیکربندی" => return menu(api, m, g, "home", false),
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
                let arg = if matches!(k, "قفل" | "lock" | "باز کردن" | "بازکردن" | "unlock")
                {
                    lock_name(arg)
                } else {
                    arg
                };
                let n = arg.parse::<u32>().unwrap_or_default();
                match k {
                    "تنظیم خوشامد" => {
                        g.media = None;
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
                        return say(&format!(
                            "• قفل {arg} {}",
                            if g.locks.insert(arg.into()) {
                                "با موفقیت فعال شد."
                            } else {
                                "از قبل قفل بود."
                            }
                        ));
                    }
                    "باز کردن" | "بازکردن" | "unlock" if LOCKS.contains(&arg) => {
                        return say(&format!(
                            "• قفل {arg} {}",
                            if g.locks.remove(arg) {
                                "با موفقیت غیرفعال شد."
                            } else {
                                "از قبل باز بود."
                            }
                        ));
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
                let outcome = match k {
                    "فیلتر" | "فیلتر کردن" => "عبارت به فیلترها اضافه شد.",
                    "حذف فیلتر" => "عبارت از فیلترها حذف شد.",
                    "افزودن پاسخ" => "پاسخ خودکار ثبت شد.",
                    "حذف پاسخ" => "پاسخ خودکار حذف شد.",
                    "تنظیم خوشامد" => "پیام خوشامد ذخیره و فعال شد.",
                    "تنظیم قوانین" => "قوانین گروه ثبت شد.",
                    "تنظیم لینک" => "لینک گروه ذخیره شد.",
                    _ => return say(&format!("✅ {k} ◂ {arg}")),
                };
                return say(outcome);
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
    let mut api = Telegram(
        ureq::AgentBuilder::new().redirects(0).build(),
        token,
        String::new(),
    );
    let me = api.call("getMe", json!({}))?;
    let bot = id(&me["id"]);
    let name = s(&me["username"]);
    if bot <= 0 {
        return Err("invalid bot".into());
    }
    api.2 = name.to_string();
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
        fn convert(&self, _: &V, file: &str, sticker: bool) -> Res<()> {
            self.call(
                if sticker { "sendSticker" } else { "sendPhoto" },
                json!({"file":file}),
            )
            .map(|_| ())
        }
        fn call(&self, k: &str, v: V) -> Res<V> {
            let x = id(&v["user_id"]);
            self.0.borrow_mut().push((k.into(), v));
            if k == "getChatAdministrators" {
                return Ok(
                    json!([{"status":"creator","user":{"first_name":"Sara","username":"sara","id":1}},{"status":"administrator","user":{"id":2,"first_name":"A&B"}},{"status":"administrator","user":{"id":9,"is_bot":true}},{"status":"administrator","is_anonymous":true,"user":{"id":8,"first_name":"Hidden"}}]),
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
    #[test]
    fn single_report_and_cooldown() {
        let a = Mock::default();
        let mut g = Group::default();
        a.run(&mut g, 3, "گزارش <سلام>", 4);
        a.run(&mut g, 5, "گزارش", 4);
        let calls = a.0.borrow();
        let replies: Vec<_> = calls.iter().filter(|(k, _)| k == "sendMessage").collect();
        assert_eq!(replies.len(), 1);
        let p = &replies[0].1;
        let t = s(&p["text"]);
        assert!(
            t.contains("id=1")
                && t.contains("id=2")
                && !t.contains("A&amp;B")
                && !t.contains("Sara")
                && t.matches('\u{2063}').count() == 2
                && t.starts_with("گزارش شما برای مدیران گروه ارسال شد")
                && t.contains("&lt;سلام&gt;")
        );
        assert!(!t.contains("Hidden") && !t.contains("id=9"));
        assert_eq!(p["reply_parameters"]["message_id"], 7);
        assert_eq!(
            p["reply_markup"]["inline_keyboard"][0][0]["callback_data"],
            "resolve"
        );
    }
    #[test]
    fn report_without_reply_in_topic() {
        let a = Mock::default();
        let mut g = Group::default();
        handle(&a,99,"dg",&mut g,&mut Flood::default(),&json!({"message":{"chat":{"id":-1},"from":{"id":4},"message_id":55,"is_topic_message":true,"message_thread_id":11,"text":"/report@dg تست"}})).unwrap();
        let calls = a.0.borrow();
        let p = &calls.last().unwrap().1;
        assert_eq!(p["message_thread_id"], 11);
        assert_eq!(p["reply_parameters"]["message_id"], 55)
    }
    #[test]
    fn only_admin_resolves() {
        for u in [2, 3] {
            let a = Mock::default();
            handle(&a,99,"dg",&mut Group::default(),&mut Flood::default(),&json!({"callback_query":{"from":{"id":u},"message":{"chat":{"id":-1},"message_id":9},"data":"resolve"}})).unwrap();
            assert_eq!(a.has("editMessageText"), u == 2)
        }
    }
    #[test]
    fn vip_echo_without_mod_rights() {
        let a = Mock::default();
        let mut g = Group::default();
        g.vip.insert(3);
        a.run(&mut g, 3, "بگوو سلام ۱۲", 4);
        a.run(&mut g, 3, "بن", 4);
        a.run(&mut g, 3, "قفل لینک", 0);
        assert!(a.has("deleteMessage"));
        assert!(!a.has("banChatMember"));
        assert!(g.locks.is_empty());
        let calls = a.0.borrow();
        let p = &calls.iter().find(|(k, _)| k == "sendMessage").unwrap().1;
        assert_eq!(p["text"], "سلام ۱۲");
        assert_eq!(p["reply_parameters"]["message_id"], 7);
    }
    #[test]
    fn echo_plain_and_unauthorized() {
        for u in [1, 2, 3, 4] {
            let mut g = Group::default();
            g.mods.insert(4);
            let a = Mock::default();
            handle(&a,99,"dg",&mut g,&mut Flood::default(),&json!({"message":{"chat":{"id":-1},"from":{"id":u},"message_id":6,"text":"بگوو سلام"}})).unwrap();
            assert_eq!(a.has("deleteMessage"), u != 3);
            assert_eq!(a.has("sendMessage"), u != 3);
            assert!(
                a.0.borrow()
                    .iter()
                    .all(|(_, p)| p["reply_parameters"].is_null())
            )
        }
    }
    #[test]
    fn alias_locks_and_warnings() {
        let a = Mock::default();
        let mut g = Group::default();
        a.run(&mut g, 1, "قفل موزیک", 0);
        assert!(g.blocked(&json!({"audio":{}}), "", now()));
        a.run(&mut g, 1, "بازکردن موزیک", 0);
        assert!(g.locks.is_empty());
        g.warn.insert(4, 2);
        a.run(&mut g, 1, "کسر اخطار", 4);
        assert_eq!(g.warn[&4], 1);
        a.run(&mut g, 1, "افزودن ویژه", 4);
        assert!(g.vip.contains(&4));
    }
    #[test]
    fn welcome_media_and_tags() {
        let a = Mock::default();
        let mut g: Group = serde_json::from_str(r#"{"greet":true}"#).unwrap();
        handle(&a,99,"dg",&mut g,&mut Flood::default(),&json!({"message":{"chat":{"id":-1},"from":{"id":1},"text":"تنظیم خوشامد","reply_to_message":{"message_id":5,"photo":[{"file_id":"pic"}],"caption":"FIRST_NAME USERID"}}})).unwrap();
        handle(&a,99,"dg",&mut g,&mut Flood::default(),&json!({"message":{"chat":{"id":-1},"from":{"id":3},"new_chat_members":[{"id":3,"first_name":"Maryam"}]}})).unwrap();
        assert!(a.has("sendPhoto"));
        assert_eq!(a.0.borrow().last().unwrap().1["caption"], "Maryam 3");
    }
    #[test]
    fn delete_respects_topic_and_age() {
        let a = Mock::default();
        let mut g = Group::default();
        g.recent
            .extend([(1, 0, now()), (2, 9, now()), (3, 0, now() - 172801)]);
        a.run(&mut g, 1, "حذف ۱۰۰", 0);
        let calls = a.0.borrow();
        let p = &calls.iter().find(|(k, _)| k == "deleteMessages").unwrap().1;
        assert_eq!(p["message_ids"], json!([1]));
    }
    #[test]
    fn static_image_roundtrip() {
        let photo = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=320x160",
                "-frames:v",
                "1",
                "-threads",
                "1",
                "-c:v",
                "mjpeg",
                "-f",
                "image2pipe",
                "pipe:1",
            ])
            .output()
            .unwrap()
            .stdout;
        let webp = transcode(photo, true).unwrap();
        assert_eq!(&webp[8..12], b"WEBP");
        let jpg = transcode(webp, false).unwrap();
        assert!(jpg.starts_with(&[255, 216, 255]));
        assert!(transcode(vec![1, 2, 3], true).is_err());
    }
    #[test]
    fn reply_media_commands() {
        for (cmd, media, want) in [
            (
                "تبدیل",
                json!({"photo":[{"file_id":"small"},{"file_id":"big"}]}),
                "sendSticker",
            ),
            (
                "استیکر به عکس",
                json!({"sticker":{"file_id":"id"}}),
                "sendPhoto",
            ),
            (
                "عکس به استیکر",
                json!({"document":{"file_id":"png"}}),
                "sendSticker",
            ),
            (
                "عکس",
                json!({"sticker":{"file_id":"id","is_video":true}}),
                "sendMessage",
            ),
        ] {
            let a = Mock::default();
            handle(&a,99,"dg",&mut Group::default(),&mut Flood::default(),&json!({"message":{"chat":{"id":-1},"from":{"id":5},"text":cmd,"reply_to_message":media}})).unwrap();
            assert!(a.has(want));
        }
    }
    #[test]
    fn pack_per_sender_and_restart() {
        let a = Mock::default();
        let dir = std::env::temp_dir().join(format!("digiguard-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let put = |id: i64, api: &Mock| {
            add_personal(
                api,
                &json!({"id":id,"first_name":"Alex"}),
                "test_bot",
                &json!({"file_id":"example"}),
                dir.join(pack_path(id)).to_str().unwrap(),
            )
            .unwrap()
        };
        let one = put(55, &a);
        let two = put(56, &a);
        assert_ne!(one, two);
        assert!(one.ends_with("_by_test_bot"));
        let b = Mock::default();
        assert_eq!(put(55, &b), one);
        assert!(b.has("addStickerToSet"));
        assert!(!b.has("createNewStickerSet"));
        assert_eq!(b.0.borrow()[0].1["user_id"], 55);
        assert_eq!(a.0.borrow()[1].1["user_id"], 56);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn group_reply_in_topic() {
        let a = Mock::default();
        let msg = json!({"message":{"chat":{"id":-1},"from":{"id":44,"first_name":"سارا"},"message_id":123,"is_topic_message":true,"message_thread_id":12,"text":"دیجی"}});
        handle(
            &a,
            99,
            "dg",
            &mut Group::default(),
            &mut Flood::default(),
            &msg,
        )
        .unwrap();
        let calls = a.0.borrow();
        let p = &calls.last().unwrap().1;
        assert_eq!(p["reply_parameters"]["message_id"], 123);
        assert_eq!(p["message_thread_id"], 12);
        assert!(
            [
                "بگو گلم",
                "ها",
                "نمه",
                "بگوشم",
                "اینجام",
                "صدام نکن",
                "منی چاغیر"
            ]
            .contains(&s(&p["text"]))
        );
    }
    #[test]
    fn menu_edits_and_authorizes() {
        let mut g = Group::default();
        for (uid, action, edits) in [
            (3, "ui:lists", false),
            (3, "ui:help", true),
            (3, "help:echo", true),
            (3, "toggle:لینک", false),
            (2, "ui:locks0", true),
            (2, "toggle:لینک", true),
            (2, "ui:close", true),
        ] {
            let a = Mock::default();
            handle(&a,99,"dg",&mut g,&mut Flood::default(),&json!({"callback_query":{"id":"test","from":{"id":uid},"message":{"message_id":12,"chat":{"id":-1}},"data":action}})).unwrap();
            assert!(a.has("answerCallbackQuery"));
            assert_eq!(a.has("editMessageText"), edits);
            assert!(!a.has("deleteMessage") && !a.has("sendMessage"));
        }
        assert!(g.locks.contains("لینک"));
    }
    #[test]
    fn specific_replies() {
        let a = Mock::default();
        let mut g = Group::default();
        for cmd in ["سکوت ۱۵", "قفل لینک", "قفل لینک", "تنظیمات"] {
            a.run(&mut g, 1, cmd, 4)
        }
        let calls = a.0.borrow();
        let lines: Vec<_> = calls
            .iter()
            .filter(|(k, _)| k == "sendMessage")
            .map(|(_, v)| s(&v["text"]))
            .collect();
        assert!(lines[0].contains("15 دقیقه") && lines[0].contains("id=4"));
        assert!(lines[1].contains("با موفقیت فعال شد") && lines[2].contains("از قبل"));
        assert!(!lines[3].contains("None") && !lines[3].contains("false"));
    }
    #[test]
    fn specific_vip_authority_is_local_and_revocable() {
        let a = Mock::default();
        let mut g = Group::default();
        a.run(&mut g, OWNER, "تنظیم ویژه", 6);
        a.run(&mut g, 2, "فعال کردن مدیریت ویژه", OWNER);
        a.run(&mut g, 1, "فعال کردن مدیریت ویژه", 3);
        assert!(g.vip_delegate_grantor.is_none() && g.vip.is_empty());
        a.run(&mut g, 1, "فعال کردن مدیریت ویژه", OWNER);
        assert_eq!(g.vip_delegate_grantor, Some(1));
        a.run(&mut g, OWNER, "تنظیم ویژه", 6);
        a.run(&mut g, 3, "تنظیم ویژه", 7);
        a.run(&mut g, OWNER, "تنظیم مدیر", 7);
        a.run(&mut g, OWNER, "بن", 8);
        assert!(
            g.vip.contains(&6)
                && !g.vip.contains(&7)
                && g.mods.is_empty()
                && !a.has("banChatMember")
        );
        let mut other = Group::default();
        a.run(&mut other, OWNER, "تنظیم ویژه", 6);
        assert!(other.vip.is_empty());
        a.run(&mut g, OWNER, "حذف ویژه", 6);
        assert!(g.vip.is_empty());
        a.run(&mut g, 1, "لغو مدیریت ویژه", 0);
        a.run(&mut g, OWNER, "تنظیم ویژه", 6);
        assert!(g.vip.is_empty());
        g.vip_delegate_grantor = Some(2);
        a.run(&mut g, OWNER, "تنظیم ویژه", 6);
        assert!(g.vip.is_empty() && g.vip_delegate_grantor.is_none());
    }
    #[test]
    fn sample_responses() {
        assert_eq!(duration_text(30392), "21 روز و 2 ساعت و 32 دقیقه");
        assert_eq!(
            tehran_date(1797206880),
            "✅ ساعت: ( ۰۳:۳۸ )\n✅ تاریخ: ( دوشنبه ۲۳ آذر ۱۴۰۵ )"
        );
        let a = Mock::default();
        let mut g = Group::default();
        handle(&a,99,"dg",&mut g,&mut Flood::default(),&json!({"message":{"chat":{"id":-1},"text":"تنظیم ویژه","from":{"id":1},"reply_to_message":{"from":{"id":4,"first_name":"A&B"}}}})).unwrap();
        assert_eq!(
            a.0.borrow().last().unwrap().1["text"],
            "› کاربر ( <a href=\"tg://user?id=4\">A&amp;B</a> )\n\n›› به لیست کاربران ویژه اضافه شد."
        );
        a.run(&mut g, 1, "تنظیم ویژه", 1);
        assert!(!g.vip.contains(&1));
    }
    #[test]
    fn locked_group_vip_and_local_admin() {
        let mut g = Group::default();
        let setup = Mock::default();
        setup.run(&mut g, 1, "تنظیم ویژه", 3);
        setup.run(&mut g, 1, "قفل گروه", 0);
        assert!(g.locks.contains("گروه"));
        let plain = Mock::default();
        plain.run(&mut g, 5, "سلام", 0);
        assert!(plain.has("deleteMessage"));
        let vip = Mock::default();
        for text in ["سلام", "بن", "میوت ۱۵", "سکوت", "تنظیم ادمین"] {
            vip.run(&mut g, 3, text, 4)
        }
        assert!(
            !vip.has("deleteMessage")
                && !vip.has("banChatMember")
                && !vip.has("restrictChatMember")
                && g.mods.is_empty()
        );
        setup.run(&mut g, 1, "تنظیم ادمین", 3);
        assert!(g.mods.contains(&3));
        let mut saved: Group = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let admin = Mock::default();
        admin.run(&mut saved, 3, "میوت ۱۵", 4);
        admin.run(&mut saved, 3, "بن", 5);
        assert!(admin.has("restrictChatMember") && admin.has("banChatMember"));
        assert!(!admin.has("promoteChatMember") && !admin.has("deleteMessage"));
        setup.run(&mut saved, 1, "حذف ادمین", 3);
        assert!(saved.vip.contains(&3) && !saved.mods.contains(&3));
        let removed = Mock::default();
        removed.run(&mut saved, 3, "سلام", 0);
        removed.run(&mut saved, 3, "بن", 6);
        removed.run(&mut saved, 3, "سکوت", 6);
        assert!(
            !removed.has("deleteMessage")
                && !removed.has("banChatMember")
                && !removed.has("restrictChatMember")
        );
    }
    #[test]
    fn only_creator_manages_internal_admins() {
        let mut g = Group::default();
        let api = Mock::default();
        api.run(&mut g, 2, "تنظیم ادمین ۷", 0);
        assert!(g.mods.is_empty());
        api.run(&mut g, 1, "تنظیم ادمین ۷", 0);
        api.run(&mut g, 7, "تنظیم ادمین", 8);
        api.run(&mut g, 2, "حذف ادمین", 7);
        assert!(g.mods.contains(&7) && !g.mods.contains(&8));
        api.run(&mut g, 1, "حذف ادمین ۷", 0);
        assert!(g.mods.is_empty());
    }
    #[test]
    fn welcome_recovery_and_preview() {
        let mut g: Group =
            serde_json::from_str(r#"{"greet":false,"welcome":"سلام FIRST_NAME"}"#).unwrap();
        let api = Mock::default();
        api.run(&mut g, 3, "/welcome", 0);
        assert!(!g.greet);
        api.run(&mut g, 1, "/welcome@dg", 0);
        assert!(g.greet && g.last_join.is_none() && g.joins.is_empty());
        assert_eq!(g.welcome, "سلام FIRST_NAME");
        assert!(serde_json::from_str::<Group>("{}").unwrap().greet);
        let saved: Group = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        assert!(saved.greet);
        api.run(&mut g, 1, "خوشامد خاموش", 0);
        api.run(&mut g, 1, "تست خوشامد", 0);
        assert!(!g.greet);
    }
    #[test]
    fn failed_join_is_retried_and_batch_continues() {
        struct FailFirst(RefCell<usize>);
        impl Api for FailFirst {
            fn convert(&self, _: &V, _: &str, _: bool) -> Res<()> {
                unreachable!()
            }
            fn call(&self, k: &str, _: V) -> Res<V> {
                assert_eq!(k, "sendMessage");
                let mut n = self.0.borrow_mut();
                *n += 1;
                if *n <= 2 {
                    Err("unavailable")
                } else {
                    Ok(json!(true))
                }
            }
        }
        let a = FailFirst(RefCell::new(0));
        let mut g = Group {
            greet: true,
            ..Group::default()
        };
        let chat = json!({"id":-3,"type":"supergroup","title":"Test"});
        let user = json!({"id":44,"first_name":"A&B"});
        let service = json!({"message":{"chat":chat,"message_id":9,"new_chat_members":[user,{"id":45,"first_name":"Test"}]}});
        let event = json!({"chat_member":{"chat":chat,"old_chat_member":{"status":"left"},"new_chat_member":{"status":"member","user":user}}});
        handle(&a, 99, "dg", &mut g, &mut Flood::default(), &service).unwrap();
        assert!(!g.joins.contains_key(&44) && g.joins.contains_key(&45));
        for _ in 0..2 {
            handle(&a, 99, "dg", &mut g, &mut Flood::default(), &event).unwrap();
        }
        assert_eq!(*a.0.borrow(), 4);
        assert!(g.joins.contains_key(&44));
    }
}
