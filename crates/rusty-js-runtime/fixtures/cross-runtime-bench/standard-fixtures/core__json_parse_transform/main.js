function payload(n) {
  const records = [];
  for (let i = 0; i < n; i++) {
    records.push({
      id: i,
      name: "record_" + i,
      score: (i * 13) % 1000,
      active: (i & 1) === 0,
      tags: ["alpha", "beta", i % 7 === 0 ? "special" : "normal"],
      meta: { version: (i % 5) + 1, updated: 1700000000 + i * 11 },
    });
  }
  return JSON.stringify({ records });
}

const text = payload(120);
let checksum = 0;
let lastLen = 0;
for (let iter = 0; iter < 250; iter++) {
  const parsed = JSON.parse(text);
  const mapped = parsed.records
    .filter((row) => row.active && row.score > 100)
    .map((row) => ({ id: row.id, label: row.name + "_" + row.meta.version, bucket: Math.floor(row.score / 100) }));
  const out = JSON.stringify(mapped);
  lastLen = out.length;
  for (let i = 0; i < out.length; i++) checksum = (checksum + out.charCodeAt(i)) | 0;
}

console.log("json_parse_transform len=" + lastLen + " checksum=" + checksum);
