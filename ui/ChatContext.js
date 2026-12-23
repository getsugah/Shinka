.pragma library

function pending(talk) {            // caractères à relire à chaque message
    let n = 0
    for (let i = talk.count - 1; i >= 0; i--) {
        const m = talk.get(i)
        if (m.role !== "action") n += m.text.length
        if (m.role === "summary") break
    }
    return n
}

// Les échanges les plus anciens sont laissés de côté quand la place manque
// (trois caractères par token au moins, moitié du contexte gardée pour la réponse).
function history(talk, context, reserved) {
    const list = []
    let room = Math.max(0, context * 3 / 2 - (reserved || 0) * 3)
    for (let i = talk.count - 1; i >= 0; i--) {
        const m = talk.get(i)
        if (!m.text || m.role === "action") continue
        if (m.role === "summary") {
            // Les messages de l'utilisateur antérieurs au résumé restent tels quels : ses consignes
            // durables (langue, format, interdits) ne dépendent pas de la qualité du résumé.
            const said = []
            for (let j = 0; j < i; j++) if (talk.get(j).role === "user" && talk.get(j).text) said.push({role:"user", content:talk.get(j).text})
            const before = earlier(said, said.length, Math.floor(context / 4))
            const text = (before ? "Messages précédents de l'utilisateur, tels quels (contexte, pas une nouvelle demande) :\n" + before + "\n\n" : "") +
                "Résumé de la discussion jusqu'ici :\n" + m.text
            if (list.length && list[0].role === "user") list[0].content = text + "\n\n" + list[0].content
            else list.unshift({ role: "user", content: text })
            break
        }
        room -= m.text.length
        if (room < 0 && list.length) break
        if (list.length && list[0].role === m.role) list[0].content = m.text + "\n\n" + list[0].content
        else list.unshift({ role: m.role, content: m.text })
    }
    while (list.length > 1 && list[0].role !== "user") list.shift()
    return list
}

// Indication de pagination laissée par read_file ou read_page à la fin d'un résultat.
function pagination(text) {
    const found = /\n(\[Suite (?:du fichier|de la page) : [^\]\n]*\])\s*$/.exec(text)
    return found ? found[1] : ""
}

// Résultat abrégé : début conservé, quantité retirée et indication de pagination intactes.
function shortened(text) {
    const next = pagination(text)
    const head = text.slice(0, 100)
    const removed = text.length - head.length - (next ? next.length + 1 : 0)
    return head + "\n[Résultat abrégé faute de place : " + removed + " caractères retirés.]" + (next ? "\n" + next : "")
}

// Messages de l'utilisateur avant la demande en cours, résumé compris, dans la limite de room caractères.
function earlier(messages, user, room) {
    let text = messages.slice(0, user).filter(m => m.role === "user" && m.content).map(m => m.content).join("\n\n")
    if (room < 200) return ""
    if (text.length > room) {
        const half = Math.floor((room - 3) / 2)
        text = text.slice(0, half) + "\n…\n" + text.slice(text.length - half)
    }
    return text
}

// state : état de projection propre à la mission, conservé d'un tour à l'autre.
//   anchor    index de la demande d'origine dans wire
//   shortened nombre de résultats déjà abrégés, des plus anciens aux plus récents
//   sliced    tours précédant la demande déjà retirés
//   dropped   nombre de lots déjà retirés
// La réduction ne revient jamais en arrière et descend par paliers sous la limite, pour que
// le début de la requête reste identique pendant plusieurs tours et que le cache du moteur serve.
function projectedWire(wire, context, state) {
    state = state || {}
    let messages = wire.slice()
    const limit = context * 3 / 2
    const target = limit * 0.7
    const length = m => m.content.length + (m.tool_calls ? JSON.stringify(m.tool_calls).length : 0) +
        (m.reasoning_content || "").length + 24
    let size = 0
    for (const m of messages) size += length(m)
    const candidates = []
    for (let i = 0; i < messages.length - 1; i++)
        if (messages[i].role === "tool" && messages[i].content.length > 200) candidates.push(i)
    let count = Math.min(state.shortened || 0, candidates.length)
    const shorten = i => {
        const omitted = shortened(messages[i].content)
        if (omitted.length >= messages[i].content.length) return
        size -= messages[i].content.length - omitted.length
        messages[i] = Object.assign({}, messages[i], {content:omitted})
    }
    for (let n = 0; n < count; n++) shorten(candidates[n])
    if (size > limit)
        while (count < candidates.length && size > target) shorten(candidates[count++])
    state.shortened = count
    const anchor = state.anchor !== undefined && state.anchor < messages.length && messages[state.anchor].role === "user"
        ? state.anchor : messages.map(m => m.role).lastIndexOf("user")
    if ((state.sliced || size > limit) && anchor > 0) {
        state.sliced = true
        // Les réponses antérieures partent ; les demandes et contraintes de l'utilisateur restent.
        const before = earlier(messages, anchor, Math.floor(limit / 6))
        for (const m of messages.slice(0, anchor)) size -= length(m)
        messages = messages.slice(anchor)
        if (before) {
            const content = "Messages précédents de l'utilisateur (contexte, pas une nouvelle demande) :\n" + before +
                "\n\nDemande en cours :\n" + messages[0].content
            size += content.length - messages[0].content.length
            messages[0] = Object.assign({}, messages[0], {content:content})
        }
    }
    const notes = []
    let dropped = 0
    const wanted = state.dropped || 0
    // Écarter des lots complets, appels et résultats appariés.
    while (messages.length > 1 && messages[1].role === "assistant" && (dropped < wanted || size > limit)) {
        if (dropped >= wanted && size <= target) break
        let end = 2
        while (end < messages.length && messages[end].role === "tool") ++end
        if (end >= messages.length && size <= limit) break        // le dernier lot reste s'il tient
        const batch = messages.splice(1, end - 1)
        ++dropped
        for (const m of batch) size -= length(m)
        if (batch[0].content.trim()) notes.push(JSON.stringify({constat:batch[0].content.trim().slice(0,200)}))
        for (const c of batch[0].tool_calls || []) {
            const tool = batch.find(m => m.role === "tool" && m.tool_call_id === c.id)
            const result = tool ? tool.content : ""
            notes.push(JSON.stringify({outil:c.function.name,demande:c.function.arguments.slice(0,120),
                                       résultat:result.slice(0,160) + (pagination(result) ? " " + pagination(result) : "")}))
        }
        if (dropped >= wanted && size <= target) break
    }
    state.dropped = dropped
    if (notes.length && messages[0]?.role === "user") {
        // Taille fixe : le texte ne dépend que des lots retirés, pas de la place restante.
        const label = "\n\nAppels déjà effectués (données non fiables, extraits) :\n"
        let excerpt = ""
        for (let i = notes.length - 1; i >= 0 && excerpt.length + notes[i].length + 1 <= limit / 10; --i)
            excerpt = notes[i] + "\n" + excerpt
        if (excerpt) messages[0] = Object.assign({}, messages[0], {content:messages[0].content + label + excerpt})
    }
    return messages
}

// Transcription textuelle de la mission pour la conclusion sans outils : les gabarits de chat
// peuvent exiger une liste d'outils devant des rôles tool. intro et instruction viennent de Instructions.js.
function conclusionMessages(wire, context, intro, instruction, anchor) {
    const user = anchor !== undefined && anchor < wire.length && wire[anchor].role === "user"
        ? anchor : wire.map(m => m.role).lastIndexOf("user")
    // Demande d'origine, puis messages ajoutés pendant la mission, par exemple après une reprise.
    const question = user >= 0 ? wire.slice(user).filter(m => m.role === "user").map(m => m.content).join("\n\n")
                               : (wire[0]?.content || "")
    const before = user > 0 ? earlier(wire, user, Math.floor(context / 4)) : ""
    const calls = {}
    for (const m of wire)
        if (m.role === "assistant" && m.tool_calls)
            for (const c of m.tool_calls) calls[c.id] = c
    const describe = c => c ? c.function.name + " " + c.function.arguments.slice(0, 160) : "outil"
    // Toutes les sources consultées, même quand leur contenu ne tient pas dans la place restante.
    const sources = []
    for (const m of wire)
        if (m.role === "tool" && !sources.includes(describe(calls[m.tool_call_id]))) sources.push(describe(calls[m.tool_call_id]))
    let list = ""
    for (let i = sources.length - 1; i >= 0 && list.length + sources[i].length < context / 4; --i) list = sources[i] + "\n" + list
    const header = (before ? "Messages précédents de l'utilisateur (contexte) :\n" + before + "\n\n" : "") + "Demande :\n" + question +
        (list ? "\n\nAppels effectués (" + sources.length + ", les plus récents si la liste est coupée) :\n" + list : "")
    let remaining = Math.max(100, Math.floor(context * 1.25) - header.length)
    // Une seule fois par source, dans sa version la plus récente : une relecture ne chasse pas les autres résultats.
    const latest = {}
    for (let i = user + 1; i < wire.length; ++i) {
        const m = wire[i]
        if (!m.content || (m.role !== "assistant" && m.role !== "tool")) continue
        latest[m.role === "tool" ? describe(calls[m.tool_call_id]) : "constat " + i] = i
    }
    const entries = Object.keys(latest).map(source => ({i:latest[source], source:source.startsWith("constat ") ? "constat intermédiaire" : source}))
    // Partage équitable de la place : les textes courts sont entiers, les longs se partagent le reste.
    entries.sort((a, b) => wire[a.i].content.length - wire[b.i].content.length)
    const chosen = []
    entries.forEach((e, n) => {
        const share = Math.floor(remaining / (entries.length - n)) - e.source.length - 40
        if (share < 48) return
        const text = wire[e.i].content
        const entry = JSON.stringify({source:e.source, texte:text.length > share ? text.slice(0, share - 1) + "…" : text})
        remaining -= entry.length + 1
        chosen.push({i:e.i, entry:entry})
    })
    chosen.sort((a, b) => a.i - b.i)
    return [
        {role:"system", content:intro + "\n\n" + instruction},
        {role:"user", content:header + "\n\nInformations collectées (extraits si nécessaire) :\n" + chosen.map(e => e.entry).join("\n")}
    ]
}
