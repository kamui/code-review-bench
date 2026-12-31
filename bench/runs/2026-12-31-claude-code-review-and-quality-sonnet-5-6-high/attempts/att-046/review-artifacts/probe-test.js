const C = process.cwd();
const { describe, it } = require(C + '/node_modules/mocha');
const { parse } = require(C + '/src/language/parser');
const { print } = require(C + '/src/language/printer');
const { validate } = require(C + '/src/validation/validate');
const { buildSchema } = require(C + '/src/utilities/buildASTSchema');
const { sortValueNode } = require(C + '/src/utilities/sortValueNode');
const { naturalCompare } = require(C + '/src/jsutils/naturalCompare');
const R = require(C + '/src/validation/rules/OverlappingFieldsCanBeMergedRule').OverlappingFieldsCanBeMergedRule;

const schema = buildSchema(`type Query { f(a: Int, b: Int, s: String, a9007199254740992: Int, a9007199254740993: Int): Int }`);
const run = (q) => validate(schema, parse(q), [R]).map((e) => e.message);

// copy of the removed base implementation
const stringifyValue = (v) => print(sortValueNode(v));
function oldSame(x, y) {
  if (x.length !== y.length) return false;
  return x.every((a) => {
    const b = y.find((c) => c.name.value === a.name.value);
    return b ? stringifyValue(a.value) === stringifyValue(b.value) : false;
  });
}
// copy of the head implementation
function newStr(n) {
  return print(sortValueNode({ kind: 'ObjectValue', fields: (n.arguments ?? []).map((a) => ({ kind: 'ObjectField', name: a.name, value: a.value })) }));
}

describe('probe', function () {
  this.timeout(250000);
  it('behaviour', () => {
    console.log('cmp', naturalCompare('a9007199254740992', 'a9007199254740993'));
    for (const q of [
      '{ f(a9007199254740992: 1, a9007199254740993: 2) f(a9007199254740993: 2, a9007199254740992: 1) }',
      '{ f(a: 1, a: 2) f(a: 1, a: 2) }',
      '{ f(a: 1, a: 1) f(a: 1, b: 2) }',
      '{ f(s: "x") f(s: """x""") }',
      '{ f(b: 2, a: 1) f(a: 1, b: 2) }',
    ]) {
      const sel = parse(q).definitions[0].selectionSet.selections;
      console.log(q, '| old same:', oldSame(sel[0].arguments, sel[1].arguments), '| head errors:', run(q).length);
    }
  });
  it('timing', () => {
    for (const [label, field] of [['no args', 'f'], ['two args', 'f(a: 1, b: 2)']]) {
      for (const n of [500, 1000, 2000]) {
        const doc = parse(`{ ${Array(n).fill(field).join(' ')} }`);
        const [x, y] = doc.definitions[0].selectionSet.selections;
        const pairs = (n * (n - 1)) / 2;
        let t = process.hrtime.bigint();
        validate(schema, doc, [R]);
        const head = Number(process.hrtime.bigint() - t) / 1e6;
        t = process.hrtime.bigint();
        for (let i = 0; i < pairs; i++) oldSame(x.arguments, y.arguments);
        const o = Number(process.hrtime.bigint() - t) / 1e6;
        t = process.hrtime.bigint();
        for (let i = 0; i < pairs; i++) newStr(x) !== newStr(y);
        const nw = Number(process.hrtime.bigint() - t) / 1e6;
        console.log(`${label} n=${n} validate(head)=${head.toFixed(0)}ms oldCompare=${o.toFixed(0)}ms newCompare=${nw.toFixed(0)}ms`);
      }
    }
  });
});
