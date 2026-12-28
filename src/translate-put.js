((key, list) => {
  const s = window.__kansoTranslate;
  if (!s || s.key !== key) return 0;
  const cjk = c => /[\u3000-\u30ff\p{Script=Han}\uff00-\uffef]/u.test(c || '');
  const tidy = t => t.replace(/^\s+(?=(.))/su, (w, c) => cjk(c) ? '' : ' ').replace(/(\S)\s+$/su, (w, c) => cjk(c) ? c : c + ' ');
  let count = 0;
  for (const [id, parts] of list) {
    const nodes = s.wait.get(id);
    s.wait.delete(id);
    if (!nodes || !parts.length || nodes.some(([n, was]) => !n.isConnected || n.nodeValue !== was)) continue;
    const texts = nodes.map(([n, , src]) => n.parentElement && n.parentElement.closest('a,button') ? src : '');
    parts.forEach(([i, t]) => { texts[i] = tidy(t); });
    const first = parts[0][0], last = parts[parts.length - 1][0];
    const lead = nodes[0][2].match(/^\s*/)[0], trail = nodes[nodes.length - 1][2].match(/\s*$/)[0];
    if (!cjk(texts[first].trim()[0])) texts[first] = lead + texts[first].trimStart();
    if (!cjk(texts[last].trim().slice(-1))) texts[last] = texts[last].trimEnd() + trail;
    nodes.forEach(([n, , src], i) => {
      const r = s.seen.get(n);
      s.seen.set(n, { src, out: texts[i], times: (r ? r.times : 0) + 1 });
      if (n.nodeValue !== texts[i]) n.nodeValue = texts[i];
      count++;
    });
    if (nodes.length < 2) continue;
    let top = nodes[0][0].parentNode;
    while (top && !nodes.every(([n]) => top.contains(n))) top = top.parentNode;
    if (!top) continue;
    const unit = n => { while (n.parentNode !== top) n = n.parentNode; return n; };
    const all = nodes.map(([n]) => unit(n));
    const want = [...new Set(parts.map(([i]) => all[i]))];
    const before = [...new Set(all)].filter(u => want.includes(u));
    if (before.length < 2 || before.every((u, i) => u === want[i])) continue;
    if (s.place(before, want)) {
      const m = { before, after: want };
      before.forEach(u => s.moved.set(u, m));
    }
  }
  return count;
})
