const raw = JSON.parse('{"a":1}');
const typed = raw@@( as { a: number })@@;
const frozen = [1, 2, 3]@@( as const)@@;
const checked = { a: 1 }@@( satisfies Record<string, number>)@@;
const element = document.body@@(!)@@.firstChild;
