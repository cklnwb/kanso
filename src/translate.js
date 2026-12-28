(() => {
  const K = '__kansoTranslate', target = '$TARGET$';
  const SKIP = 'script,style,noscript,textarea,code,pre,kbd,samp,svg,math,option,[contenteditable=""],[contenteditable=true],[translate=no],.notranslate,.material-icons,.material-symbols-outlined';
  if (!document.body) return null;
  let s = window[K];
  if (!s) {
    s = { key: Math.random().toString(36).slice(2), seen: new WeakMap(), wait: new Map(), next: 0, dirty: true };
    const mark = () => { s.dirty = true; };
    s.eye = new MutationObserver(mark);
    s.eye.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class', 'style', 'hidden', 'open'] });
    s.mark = mark;
    addEventListener('scroll', mark, true);
    addEventListener('resize', mark);
    s.walk = (root, seeText, seeElement) => {
      const w = document.createTreeWalker(root, 5, {
        acceptNode: n => {
          if (n.nodeType === 3) return 1;
          if (n.matches(SKIP)) return 2;
          if (n.shadowRoot) s.walk(n.shadowRoot, seeText, seeElement);
          return 1;
        },
      });
      while (w.nextNode()) w.currentNode.nodeType === 3 ? seeText(w.currentNode) : seeElement(w.currentNode);
    };
    s.moved = new Map();
    s.place = (units, order) => {
      if (units.some(u => !u.parentNode || u.parentNode !== units[0].parentNode)) return false;
      const slots = units.map(u => { const c = document.createComment(''); u.before(c); return c; });
      slots.forEach((c, i) => c.replaceWith(order[i]));
      return true;
    };
    s.unmove = u => {
      const m = s.moved.get(u);
      if (!m) return false;
      m.before.forEach(x => s.moved.delete(x));
      return s.place(m.after, m.before);
    };
    Object.defineProperty(window, K, { value: s, configurable: true });
  }
  if (!s.dirty) return null;
  s.dirty = false;
  s.wait.clear();
  for (const u of s.moved.keys()) if (!u.isConnected) s.moved.delete(u);
  const blocks = new Map(), out = [];
  const blockOf = n => {
    const e = n.parentElement;
    if (!e) return n.getRootNode().host || document.body;
    if (blocks.has(e)) return blocks.get(e);
    const d = getComputedStyle(e).display;
    const b = (d === 'inline' || d === 'contents') && e !== document.body ? blockOf(e) : e;
    blocks.set(e, b);
    return b;
  };
  const inView = new Map();
  const near = b => {
    if (!inView.has(b)) {
      const r = b.getBoundingClientRect();
      inView.set(b, (r.width > 0 || r.height > 0) && r.bottom > -innerHeight && r.top < innerHeight * 2.5);
    }
    return inView.get(b);
  };
  const known = t => {
    const all = (t.match(/\p{L}/gu) || []).length;
    if (!all) return true;
    const kana = (t.match(/[\u3040-\u30ff]/g) || []).length, han = (t.match(/\p{Script=Han}/gu) || []).length;
    if (target === 'ja') return kana > 0 && (kana + han) * 2 > all;
    return target === 'zh-CN' && !kana && han * 2 > all;
  };
  let block = null, nodes = [], size = 0;
  const flush = () => {
    const list = nodes;
    nodes = [];
    if (!list.length) return;
    const now = list.map(n => { const r = s.seen.get(n); return r && r.out === n.nodeValue ? r.src : n.nodeValue; });
    if (list.every(n => { const r = s.seen.get(n); return r && (r.out === n.nodeValue || r.times > 5); })) return;
    if (known(now.join('')) || !near(block)) return;
    if (out.length >= 120 || size > 6000) { s.dirty = true; return; }
    if (list.map(n => { while (n && n !== block && !s.moved.has(n)) n = n.parentNode; return n && s.unmove(n); }).some(Boolean)) { s.dirty = true; return; }
    const texts = now.map(t => t.replace(/\s+/g, ' '));
    const id = s.next++;
    s.wait.set(id, list.map((n, i) => [n, n.nodeValue, now[i]]));
    size += texts.join('').length;
    out.push({ i: id, t: texts });
  };
  s.walk(document.body, n => {
    const b = blockOf(n);
    if (b !== block) { flush(); block = b; }
    if (n.nodeValue.trim()) nodes.push(n);
  }, e => { if (e.localName === 'br') flush(); });
  flush();
  return { k: s.key, g: out };
})()
