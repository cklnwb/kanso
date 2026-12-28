(() => {
  const s = window.__kansoTranslate;
  if (!s) return;
  s.eye.disconnect();
  removeEventListener('scroll', s.mark, true);
  removeEventListener('resize', s.mark);
  for (const u of [...s.moved.keys()]) s.unmove(u);
  s.walk(document.body, n => { const r = s.seen.get(n); if (r && r.out === n.nodeValue) n.nodeValue = r.src; }, () => {});
  delete window.__kansoTranslate;
})()
