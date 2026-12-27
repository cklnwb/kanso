const LIGHT: &str = "https://www.youtube.com/embed/";

pub const STATE_SCRIPT: &str = "(()=>{const v=document.querySelector('video');\
return v?[isFinite(v.duration)?Math.floor(v.currentTime):0,v.paused||v.ended?0:1]:[0,0]})()";

fn param<'a>(url: &'a str, name: &str) -> Option<&'a str> {
    let q = url.split('#').next()?.split_once('?')?.1;
    q.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).filter(|v| !v.is_empty())
}

fn safe(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn parse(url: &str) -> Option<(&str, bool)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    if !matches!(host, "www.youtube.com" | "youtube.com" | "m.youtube.com") {
        return None;
    }
    let path = path.split(['?', '#']).next()?;
    let (id, light) = match path.split_once('/') {
        None if path == "watch" => (param(url, "v")?, false),
        Some(("shorts" | "live", id)) => (id, false),
        Some(("embed", id)) => (id, true),
        _ => return None,
    };
    (id.len() == 11 && id != "videoseries" && safe(id)).then_some((id, light))
}

pub fn is_video(url: &str) -> bool {
    parse(url).is_some()
}

pub fn plays(url: &str) -> bool {
    is_video(url) || url.starts_with("https://music.youtube.com/watch?") || url.starts_with("https://youtu.be/")
}

pub fn is_light(url: &str) -> bool {
    parse(url).is_some_and(|p| p.1)
}

fn list(url: &str) -> String {
    param(url, "list").filter(|l| safe(l)).map(|l| format!("&list={l}")).unwrap_or_default()
}

pub fn other(url: &str, sec: u64, playing: bool) -> Option<String> {
    let (id, light) = parse(url)?;
    let list = list(url);
    Some(if light {
        let t = if sec > 0 { format!("&t={sec}s") } else { String::new() };
        format!("https://www.youtube.com/watch?v={id}{list}{t}")
    } else {
        format!("{LIGHT}{id}?autoplay={}&start={sec}{list}", playing as u8)
    })
}

pub fn page(url: &str) -> String {
    if is_light(url) { other(url, 0, false).unwrap_or_default() } else { url.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_both_ways() {
        let w = "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL_1-a&t=5s";
        let e = other(w, 42, true).unwrap();
        assert_eq!(e, "https://www.youtube.com/embed/aqz-KE-bpKQ?autoplay=1&start=42&list=PL_1-a");
        assert!(is_light(&e) && !is_light(w));
        assert_eq!(other(&e, 50, true).unwrap(), "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL_1-a&t=50s");
        assert_eq!(page(&e), "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL_1-a");
        assert_eq!(page("https://example.com/embed/aqz-KE-bpKQ"), "https://example.com/embed/aqz-KE-bpKQ");
    }

    #[test]
    fn only_videos() {
        assert!(plays("https://www.youtube.com/live/aqz-KE-bpKQ") && plays("https://music.youtube.com/watch?v=aqz-KE-bpKQ"));
        assert!(plays("https://youtu.be/aqz-KE-bpKQ?t=5"));
        assert!(!plays("https://www.youtube.com/") && !plays("https://example.com/watch?v=aqz-KE-bpKQ"));
        assert!(is_video("https://www.youtube.com/shorts/aqz-KE-bpKQ?x=1"));
        for u in [
            "https://www.youtube.com/", "https://www.youtube.com/watch", "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=aqz-KE\"bpKQ", "https://www.youtube.com/embed/videoseries?list=PL1",
            "https://youtube.com.example.com/watch?v=aqz-KE-bpKQ", "https://music.youtube.com/watch?v=aqz-KE-bpKQ", "",
        ] {
            assert!(!is_video(u), "{u}");
        }
    }
}
