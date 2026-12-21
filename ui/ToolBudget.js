.pragma library

var presets = [20, 50, 100, 200]
var ceiling = 300

function canonical(value) {
    if (value === null || typeof value !== "object") return JSON.stringify(value)
    if (Array.isArray(value)) return "[" + value.map(canonical).join(",") + "]"
    return "{" + Object.keys(value).sort().map(key => JSON.stringify(key) + ":" + canonical(value[key])).join(",") + "}"
}

function key(call) {
    const args = call.function.arguments
    try { return call.function.name + "\n" + canonical(JSON.parse(args)) }
    catch (_) { return call.function.name + "\n" + args }
}

function repeats(recent, upcoming) {
    for (let size = 1; size <= 4 && size * 2 <= recent.length; ++size) {
        const start = recent.length - size * 2
        if (recent[start].key !== upcoming) continue
        let equal = true
        for (let i = 0; i < size; ++i) {
            const a = recent[start + i], b = recent[start + size + i]
            if (a.key !== b.key || a.result !== b.result) { equal = false; break }
        }
        if (equal) return true
    }
    return false
}
