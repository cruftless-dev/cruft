var objects = [];
for (var i = 0; i < 96; i = i + 1) {
  if ((i % 3) === 0) {
    objects.push({ kind: "a", value: i + 1, pad: 0 });
  } else if ((i % 3) === 1) {
    objects.push({ pad: 0, kind: "b", value: i + 3 });
  } else {
    objects.push({ kind: "c", other: i, value: i + 5 });
  }
}
function run() {
  var sum = 0;
  var j = 0;
  for (var i = 0; i < 4000000; i = i + 1) {
    sum = sum + objects[j].value;
    j = j + 1;
    if (j === 96) {
      j = 0;
    }
  }
  return sum;
}
console.log(run());
