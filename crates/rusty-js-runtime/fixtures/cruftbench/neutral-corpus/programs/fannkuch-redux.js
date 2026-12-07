
'use strict';
function fannkuch(n) {
  const perm = new Array(n), perm1 = new Array(n), count = new Array(n);
  for (let i = 0; i < n; i++) perm1[i] = i;
  let r = n, maxFlips = 0, checksum = 0, permCount = 0;
  while (true) {
    while (r !== 1) { count[r - 1] = r; r--; }
    for (let i = 0; i < n; i++) perm[i] = perm1[i];
    let flips = 0, k;
    while ((k = perm[0]) !== 0) {
      const k2 = (k + 1) >> 1;
      for (let i = 0; i < k2; i++) { const t = perm[i]; perm[i] = perm[k - i]; perm[k - i] = t; }
      flips++;
    }
    if (flips > maxFlips) maxFlips = flips;
    checksum += (permCount % 2 === 0) ? flips : -flips;
    permCount++;
    while (true) {
      if (r === n) return [checksum, maxFlips];
      const perm0 = perm1[0];
      let i = 0;
      while (i < r) { perm1[i] = perm1[i + 1]; i++; }
      perm1[r] = perm0;
      count[r]--;
      if (count[r] > 0) break;
      r++;
    }
  }
}
const SCALE = Math.max(1, Number(globalThis.__CRUFTBENCH_NEUTRAL_SCALE__ || 1) | 0);
const [checksum, maxFlips] = fannkuch(SCALE >= 8 ? 11 : SCALE >= 3 ? 10 : 9);
console.log('fannkuch ' + checksum + ' ' + maxFlips);
