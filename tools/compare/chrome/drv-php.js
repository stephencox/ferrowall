(async (from, to) => {
  const pages = JSON.parse(localStorage.getItem('cmppages'));
  let fr = document.getElementById('cmpframe');
  if (!fr) {
    fr = document.createElement('iframe');
    fr.id = 'cmpframe';
    fr.style.cssText = 'position:fixed;left:0;top:0;width:100vw;height:100vh;z-index:99999;background:#fff;border:0';
    document.body.appendChild(fr);
  }
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const load = (src) => new Promise((res) => { fr.onload = () => res(); fr.src = src; });
  const done = [];
  for (let key = from; key < Math.min(to, pages.length); key++) {
    await load('about:blank');
    await Promise.race([load(pages[key]), sleep(15000)]);
    await sleep(3000);
    try {
      await fr.contentWindow.eval(localStorage.getItem('cmpsig2'))(String(key));
      done.push(key);
    } catch (e) {
      done.push(key + ':ERR ' + e.message);
    }
    await sleep(800);
  }
  return done.join(',');
})
