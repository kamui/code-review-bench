// old/new bodies copied from date_picker.ts at main and review-head
const rebuild = (d) => { const t = d.toISOString().substr(0, 10).split('-'); return new Date(+t[0], t[1]-1, +t[2]) }
const oldf = (d) => rebuild(d)
const newf = (d) => { d.setTime(d.getTime() - d.getTimezoneOffset()*60000); return rebuild(d) }
// candidate fix: numbers are UTC calendar dates, strings are local ones
const fix = (v) => { const d = new Date(v); return typeof v === "number" ? new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate()) : d }
const cases = {
  "number (Python date 2019-09-20)": Date.UTC(2019, 8, 20),
  "string (picker onSelect Sep 20)": "Fri Sep 20 2019",
  "number with time (datetime 2019-09-20 23:30)": Date.UTC(2019, 8, 20, 23, 30),
}
console.log("TZ=" + process.env.TZ)
for (const [k, v] of Object.entries(cases))
  console.log(`  ${k}: old=${oldf(new Date(v)).toDateString()} | new=${newf(new Date(v)).toDateString()} | fix=${fix(v).toDateString()}`)
