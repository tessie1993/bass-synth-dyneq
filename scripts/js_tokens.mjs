// Minimal JS tokenizer for the repo's scripts: identifiers, strings, templates, comments, regexes, numbers.
const KEYWORDS_BEFORE_REGEX = new Set([
  'return', 'typeof', 'case', 'do', 'else', 'in', 'of', 'new', 'delete', 'void', 'throw', 'instanceof', 'yield', 'await',
])

// Splits JS source into tokens { t: 'id'|'str'|'tpl'|'com'|'re'|'num'|'p'|'ws', v }; joining every v gives the source.
export function tokenize(src) {
  const out = []
  const tplDepth = []
  let i = 0
  let prev = null
  const push = (t, v) => {
    out.push({ t, v })
    if (t !== 'ws' && t !== 'com') prev = { t, v }
  }
  const regexAllowed = () => {
    if (!prev) return true
    if (prev.t === 'id') return KEYWORDS_BEFORE_REGEX.has(prev.v)
    if (prev.t === 'p') return !/^[)\]}]$/.test(prev.v)
    return false
  }
  const readTemplate = (start) => {
    let j = start
    while (j < src.length) {
      if (src[j] === '\\') { j += 2; continue }
      if (src[j] === '`') return { end: j + 1, open: false }
      if (src[j] === '$' && src[j + 1] === '{') return { end: j + 2, open: true }
      j++
    }
    throw new Error('unterminated template literal')
  }
  while (i < src.length) {
    const c = src[i]
    const d = src[i + 1]
    if (/\s/.test(c)) {
      let j = i
      while (j < src.length && /\s/.test(src[j])) j++
      push('ws', src.slice(i, j)); i = j; continue
    }
    if (c === '/' && d === '/') {
      let j = src.indexOf('\n', i)
      if (j < 0) j = src.length
      push('com', src.slice(i, j)); i = j; continue
    }
    if (c === '/' && d === '*') {
      const j = src.indexOf('*/', i + 2)
      if (j < 0) throw new Error('unterminated comment')
      push('com', src.slice(i, j + 2)); i = j + 2; continue
    }
    if (c === '"' || c === "'") {
      let j = i + 1
      while (j < src.length && src[j] !== c) {
        if (src[j] === '\\') j++
        if (src[j] === '\n') throw new Error('unterminated string')
        j++
      }
      push('str', src.slice(i, j + 1)); i = j + 1; continue
    }
    if (c === '`') {
      const r = readTemplate(i + 1)
      push('tpl', src.slice(i, r.end)); i = r.end
      if (r.open) tplDepth.push(0)
      continue
    }
    if (c === '}' && tplDepth.length && tplDepth[tplDepth.length - 1] === 0) {
      tplDepth.pop()
      const r = readTemplate(i + 1)
      push('tpl', src.slice(i, r.end)); i = r.end
      if (r.open) tplDepth.push(0)
      continue
    }
    if (c === '/' && regexAllowed()) {
      let j = i + 1
      let cls = false
      while (j < src.length) {
        const ch = src[j]
        if (ch === '\\') { j += 2; continue }
        if (ch === '\n') throw new Error('unterminated regex')
        if (ch === '[') cls = true
        else if (ch === ']') cls = false
        else if (ch === '/' && !cls) break
        j++
      }
      j++
      while (j < src.length && /[A-Za-z]/.test(src[j])) j++
      push('re', src.slice(i, j)); i = j; continue
    }
    if (/[A-Za-z_$]/.test(c)) {
      let j = i
      while (j < src.length && /[\w$]/.test(src[j])) j++
      push('id', src.slice(i, j)); i = j; continue
    }
    if (/[0-9]/.test(c) || (c === '.' && /[0-9]/.test(d))) {
      let j = i
      while (j < src.length && (/[\w.]/.test(src[j]) || (/[eE]/.test(src[j - 1]) && /[+-]/.test(src[j]) && !/^0[xX]/.test(src.slice(i, j))))) j++
      push('num', src.slice(i, j)); i = j; continue
    }
    if (tplDepth.length) {
      if (c === '{') tplDepth[tplDepth.length - 1]++
      else if (c === '}') tplDepth[tplDepth.length - 1]--
    }
    push('p', c); i++
  }
  return out
}
