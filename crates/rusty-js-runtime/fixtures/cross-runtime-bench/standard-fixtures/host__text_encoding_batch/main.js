const encoder = new TextEncoder();
const decoder = new TextDecoder();
let checksum = 0;

for (let i = 0; i < 10000; i++) {
  const text = "tenant=" + (i % 101) + ";route=/api/v1/items/" + i + ";payload=abcdef0123456789";
  const bytes = encoder.encode(text);
  const round = decoder.decode(bytes);
  checksum = (checksum + bytes.length + round.charCodeAt(i % round.length)) | 0;
}

console.log("text_encoding_batch checksum=" + checksum);
