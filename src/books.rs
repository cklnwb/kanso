use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<Bookmark>>,
}

impl Bookmark {
    pub fn page(title: &str, url: &str) -> Self {
        Bookmark { title: title.into(), url: url.into(), ..Default::default() }
    }

    pub fn folder(title: &str, children: Vec<Bookmark>) -> Self {
        Bookmark { title: title.into(), children: Some(children), ..Default::default() }
    }

    pub fn name(&self) -> &str {
        if self.title.is_empty() { &self.url } else { &self.title }
    }
}

const MARK: &str = "\u{1}";

pub fn peek<'a>(list: &'a [Bookmark], path: &[usize]) -> Option<&'a Bookmark> {
    let (i, rest) = path.split_first()?;
    let b = list.get(*i)?;
    if rest.is_empty() { Some(b) } else { peek(b.children.as_ref()?, rest) }
}

pub fn kids<'a>(list: &'a [Bookmark], path: &[usize]) -> &'a [Bookmark] {
    if path.is_empty() { list } else { peek(list, path).and_then(|b| b.children.as_deref()).unwrap_or_default() }
}

pub fn paths(list: &[Bookmark], home: &[usize], keep: &impl Fn(&Bookmark) -> bool, out: &mut Vec<Vec<usize>>) {
    for (i, b) in list.iter().enumerate() {
        let path = [home, &[i]].concat();
        if keep(b) {
            out.push(path.clone());
        }
        if let Some(c) = &b.children {
            paths(c, &path, keep, out);
        }
    }
}

pub fn follow(list: &mut Vec<Bookmark>, at: &mut Vec<usize>, f: impl FnOnce(&mut Vec<Bookmark>) -> Option<Vec<Vec<usize>>>) -> Option<Vec<Vec<usize>>> {
    if let Some(b) = get(list, at) {
        b.url = MARK.into();
    }
    let r = f(list);
    if !at.is_empty() {
        let mut hit = vec![];
        paths(list, &[], &|b| b.children.is_some() && b.url == MARK, &mut hit);
        *at = hit.pop().unwrap_or_default();
        if let Some(b) = get(list, at) {
            b.url.clear();
        }
    }
    r
}

pub fn pages(list: &[Bookmark]) -> Vec<&Bookmark> {
    list.iter().flat_map(|b| b.children.as_ref().map_or_else(|| vec![b], |c| pages(c))).collect()
}

pub fn get<'a>(list: &'a mut [Bookmark], path: &[usize]) -> Option<&'a mut Bookmark> {
    let (i, rest) = path.split_first()?;
    let b = list.get_mut(*i)?;
    if rest.is_empty() { Some(b) } else { get(b.children.as_mut()?, rest) }
}

fn inside<'a>(list: &'a mut Vec<Bookmark>, path: &[usize]) -> Option<&'a mut Vec<Bookmark>> {
    if path.is_empty() { Some(list) } else { get(list, path)?.children.as_mut() }
}

pub fn remove(list: &mut Vec<Bookmark>, path: &[usize]) -> Option<Bookmark> {
    let (i, parent) = path.split_last()?;
    let v = inside(list, parent)?;
    (*i < v.len()).then(|| v.remove(*i))
}

pub fn insert(list: &mut Vec<Bookmark>, parent: &[usize], at: usize, b: Bookmark) -> Option<Vec<usize>> {
    let v = inside(list, parent)?;
    let at = at.min(v.len());
    v.insert(at, b);
    Some([parent, &[at]].concat())
}

pub fn tops(sel: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut v = sel.to_vec();
    v.sort();
    v.dedup();
    let mut out: Vec<Vec<usize>> = vec![];
    for p in v {
        if !out.last().is_some_and(|o| p.starts_with(o)) {
            out.push(p);
        }
    }
    out
}

pub fn relocate(list: &mut Vec<Bookmark>, from: &[Vec<usize>], parent: &[usize], at: usize) -> Option<Vec<Vec<usize>>> {
    let from = tops(from);
    if from.is_empty() || from.iter().any(|f| parent.starts_with(f) || get(list, f).is_none()) {
        return None;
    }
    let mut at = at.min(inside(list, parent)?.len());
    let mut parent = parent.to_vec();
    let mut taken = vec![];
    for f in from.iter().rev() {
        let (&i, home) = f.split_last()?;
        taken.push(remove(list, f)?);
        let k = home.len();
        if parent == home {
            at -= (at > i) as usize;
        } else if parent.len() > k && parent.starts_with(home) && parent[k] > i {
            parent[k] -= 1;
        }
    }
    taken.into_iter().rev().enumerate().map(|(n, b)| insert(list, &parent, at + n, b)).collect()
}

pub fn gather(list: &mut Vec<Bookmark>, sel: &[Vec<usize>], name: &str) -> Option<Vec<usize>> {
    let sel = tops(sel);
    let (i, parent) = sel.first()?.split_last()?;
    let new = relocate(list, &sel, parent, *i)?;
    let (i, parent) = new.first()?.split_last()?;
    let mut v: Vec<Bookmark> = new.iter().rev().filter_map(|p| remove(list, p)).collect();
    v.reverse();
    insert(list, parent, *i, Bookmark::folder(name, v))
}

pub fn remove_url(list: &mut Vec<Bookmark>, url: &str) {
    list.retain(|b| b.children.is_some() || b.url != url);
    for b in list {
        if let Some(c) = &mut b.children {
            remove_url(c, url);
        }
    }
}

pub fn merge(list: &mut Vec<Bookmark>, new: Vec<Bookmark>) -> (usize, usize) {
    fn walk(list: &mut Vec<Bookmark>, at: &[usize], new: Vec<Bookmark>, n: &mut (usize, usize)) {
        for b in new {
            if let Some(c) = b.children {
                let Some(v) = inside(list, at) else { return };
                let found = v.iter().position(|o| o.children.is_some() && o.title == b.title);
                let i = found.unwrap_or_else(|| {
                    v.push(Bookmark::folder(&b.title, vec![]));
                    v.len() - 1
                });
                walk(list, &[at, &[i]].concat(), c, n);
                continue;
            }
            let loose = list.iter().position(|o| o.children.is_none() && o.url == b.url);
            let moved = match loose {
                Some(i) if !at.is_empty() => Some(std::mem::take(&mut list[i])),
                Some(_) => continue,
                None if pages(list).iter().any(|o| o.url == b.url) => continue,
                None => None,
            };
            if moved.is_some() { n.1 += 1 } else { n.0 += 1 }
            if let Some(v) = inside(list, at) {
                v.push(moved.unwrap_or(b));
            }
        }
    }
    fn prune(list: &mut Vec<Bookmark>) {
        for b in list.iter_mut() {
            if let Some(c) = &mut b.children {
                prune(c);
            }
        }
        list.retain(|b| b.children.is_some() || !b.url.is_empty());
    }
    let mut n = (0, 0);
    walk(list, &[], new, &mut n);
    prune(list);
    n
}

pub fn parse_html(html: &str) -> Vec<Bookmark> {
    let low = html.to_ascii_lowercase();
    let mut stack: Vec<(Option<String>, Vec<Bookmark>)> = vec![(None, vec![])];
    let mut title: Option<String> = None;
    let close = |stack: &mut Vec<(Option<String>, Vec<Bookmark>)>| {
        if stack.len() > 1
            && let Some((name, v)) = stack.pop()
            && let Some(top) = stack.last_mut()
        {
            match name {
                Some(t) => top.1.push(Bookmark::folder(&t, v)),
                None => top.1.extend(v),
            }
        }
    };
    let mut at = 0;
    while let Some(i) = low[at..].find('<').map(|n| at + n) {
        let Some(gt) = low[i..].find('>').map(|n| i + n) else { break };
        let tag = &low[i..gt];
        at = gt + 1;
        let body = |end: &str| low[gt..].find(end).map(|n| (gt + n, unescape(&html[gt + 1..gt + n])));
        if tag.starts_with("<h3") {
            let Some((end, t)) = body("</h3>") else { break };
            title = Some(t);
            at = end;
        } else if tag == "<dl" || tag.starts_with("<dl ") {
            stack.push((title.take(), vec![]));
        } else if tag.starts_with("</dl") {
            close(&mut stack);
        } else if tag.starts_with("<a ") {
            let Some((end, t)) = body("</a>") else { break };
            at = end;
            let Some(h) = tag.find("href=\"").map(|n| i + n + 6) else { continue };
            let Some(q) = html[h..gt].find('"') else { continue };
            let url = unescape(&html[h..h + q]);
            if (url.starts_with("http://") || url.starts_with("https://"))
                && let Some(top) = stack.last_mut()
            {
                top.1.push(Bookmark::page(&t, &url));
            }
        }
    }
    while stack.len() > 1 {
        close(&mut stack);
    }
    stack.pop().map(|s| s.1).unwrap_or_default()
}

pub fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_go_into_a_new_folder() {
        let p = |n: &str| Bookmark::page(n, n);
        let mut v = vec![p("a"), p("b"), Bookmark::folder("F", vec![p("c"), p("d")]), p("e")];
        assert_eq!(gather(&mut v, &[vec![3], vec![2, 0], vec![1]], "N"), Some(vec![1]));
        assert_eq!(v, [p("a"), Bookmark::folder("N", vec![p("b"), p("c"), p("e")]), Bookmark::folder("F", vec![p("d")])]);
        assert_eq!(gather(&mut v, &[vec![1], vec![1, 0]], "M"), Some(vec![1]));
        assert_eq!(v[1].children.as_ref().map(|c| c.len()), Some(1));
    }

    fn p(n: &str) -> Bookmark {
        Bookmark::page(n, &format!("https://{n}.test/"))
    }
    fn f(n: &str, c: Vec<Bookmark>) -> Bookmark {
        Bookmark::folder(n, c)
    }
    fn show(list: &[Bookmark]) -> String {
fn walk(list: &[Bookmark], deep: usize, out: &mut Vec<String>) {
            for b in list {
                out.push(format!("{}{}", "-".repeat(deep), b.title));
                walk(b.children.as_deref().unwrap_or_default(), deep + 1, out);
            }
        }
        let mut out = vec![];
        walk(list, 0, &mut out);
        out.join(" ")
    }

    #[test]
    fn moves_anywhere_but_into_itself() {
        let start = || vec![p("a"), f("F", vec![p("b"), f("G", vec![p("c")])]), p("d")];
        for (from, to, at, want) in [
            (vec![0], vec![1, 1], 1, "F -b -G --c --a d"),
            (vec![1, 1, 0], vec![], 0, "c a F -b -G d"),
            (vec![0], vec![], 3, "F -b -G --c d a"),
            (vec![2], vec![], 0, "d a F -b -G --c"),
            (vec![1, 0], vec![1], 2, "a F -G --c -b d"),
        ] {
            let mut v = start();
            assert!(relocate(&mut v, &[from], &to, at).is_some());
            assert_eq!(show(&v), want);
        }
        let mut v = start();
        for (from, to) in [(vec![1], vec![1, 1]), (vec![1], vec![1]), (vec![0], vec![2]), (vec![9], vec![])] {
            assert!(relocate(&mut v, &[from], &to, 0).is_none());
        }
        assert_eq!(v, start());
        for (from, to, at, want, new) in [
            (vec![vec![1, 0], vec![1, 1, 0]], vec![], 9, "a F -G d b c", vec![vec![3], vec![4]]),
            (vec![vec![2], vec![0]], vec![1, 1], 0, "F -b -G --a --d --c", vec![vec![0, 1, 0], vec![0, 1, 1]]),
            (vec![vec![1, 1, 0], vec![1], vec![1, 0]], vec![], 0, "F -b -G --c a d", vec![vec![0]]),
            (vec![vec![0], vec![2]], vec![], 2, "F -b -G --c a d", vec![vec![1], vec![2]]),
        ] {
            let mut v = start();
            assert_eq!(relocate(&mut v, &from, &to, at), Some(new));
            assert_eq!(show(&v), want);
        }
    }

    #[test]
    fn reads_folders_from_html() {
        let h = "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META CONTENT=\"text/html\"><TITLE>B</TITLE><H1>B</H1>\n<DL><p>\n\
            <DT><H3 ADD_DATE=\"1\" PERSONAL_TOOLBAR_FOLDER=\"true\">バー &amp; 1</H3>\n<DL><p>\n\
            <DT><A HREF=\"https://a.test/?x=1&amp;y=2\" ICON=\"data:x\">A &lt;あ&gt;</A>\n\
            <DT><H3>中</H3><DL><p><DT><A HREF=\"https://b.test/\">B</A></DL><p>\n<DT><H3>空</H3><DL><p></DL><p>\n</DL><p>\n\
            <DT><A HREF=\"javascript:1\">J</A><DT><A HREF=\"https://c.test/\">C</A>\n</DL><p>";
        let v = parse_html(h);
        assert_eq!((v.len(), v[0].title.as_str(), v[1].url.as_str()), (2, "バー & 1", "https://c.test/"));
        let bar = v[0].children.as_ref().unwrap();
        assert_eq!(bar[0], Bookmark::page("A <あ>", "https://a.test/?x=1&y=2"));
        assert_eq!(bar[1].children.as_ref().unwrap()[0].title, "B");
        assert_eq!(bar[2].children, Some(vec![]));
        assert!(parse_html("<DL><DT><H3>x</H3><DL><DT><A HREF=\"https://a.test/\">途中").len() <= 1);
    }

    #[test]
    fn import_sorts_loose_ones_into_folders() {
        let mut v = vec![p("a"), p("mine"), p("b"), f("F", vec![p("c")])];
        let new = vec![f("F", vec![p("b"), p("c"), p("n")]), f("G", vec![p("a")]), p("mine")];
        assert_eq!(merge(&mut v, new.clone()), (1, 2));
        assert_eq!(show(&v), "mine F -c -b -n G -a");
        assert_eq!(merge(&mut v, new), (0, 0));
        remove_url(&mut v, "https://b.test/");
        assert_eq!(pages(&v).len(), 4);
    }

    #[test]
    fn old_flat_file_still_loads() {
        let v: Vec<Bookmark> = serde_json::from_str(r#"[{"title":"A","url":"https://a.test/"}]"#).unwrap();
        assert_eq!(v, [Bookmark::page("A", "https://a.test/")]);
        assert_eq!(serde_json::to_string(&v).unwrap(), r#"[{"title":"A","url":"https://a.test/"}]"#);
    }
}
