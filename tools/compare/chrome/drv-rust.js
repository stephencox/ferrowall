(async (from, to) => {
  const pages = JSON.parse(localStorage.getItem('cmppages'));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const done = [];
  for (let key = from; key < Math.min(to, pages.length); key++) {
    performance.clearResourceTimings();
    location.hash = '#' + pages[key].replace(/#/g, '!');
    await sleep(3000);
    try {
      await eval(localStorage.getItem('cmpsig2'))(String(key));
      done.push(key);
    } catch (e) {
      done.push(key + ':ERR ' + e.message);
    }
    await sleep(800);
  }
  return done.join(',');
})
