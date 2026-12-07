var sets = [];
for (var s = 0; s < 8; s++) {
  var set = [];
  var gap = 3 + (s & 3);
  var width = 1 + (s & 7);
  for (var i = 0; i < 384; i++) {
    set.push(gap + (i & 3));
    set.push(width + ((i + s) & 1));
  }
  sets.push(set);
}

function inRangePairSet(code, set) {
  var pos = 0x10000;
  for (var i = 0; i < set.length; i += 2) {
    pos += set[i];
    if (pos > code) {
      return 0;
    }
    pos += set[i + 1];
    if (pos >= code) {
      return 1;
    }
  }
  return 0;
}

var hits = 0;
var misses = 0;
var hash = 2166136261;

for (var pass = 0; pass < 180; pass++) {
  for (var j = 0; j < 4096; j++) {
    var set = sets[(j + pass) & 7];
    var code = 0x10001 + (((j * 17 + pass * 29) & 4095) * 2);
    var found = inRangePairSet(code, set);
    if (found) {
      hits++;
    } else {
      misses++;
    }
    hash = (hash + ((found + code + (j & 31)) * 131)) >>> 0;
  }
}

console.log("acorn-micro-astral-indexed-range-loop", hits, misses, hash >>> 0);
