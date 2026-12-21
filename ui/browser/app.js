"use strict";
const $ = id => document.getElementById(id);
let current = "", state = {}, sending = false, speed = null, memoryOffset = 0;
const messages = $("chat");

function node(tag, value, style) {
  const el = document.createElement(tag);
  if (value) el.textContent = value;
  if (style) el.className = style;
  return el;
}
async function api(op, args = {}, body) {
  const opts = {headers: {"X-Shinka-Web": "1"}, cache: "no-store"};
  if (body !== undefined) {
    opts.method = "POST";
    opts.headers["Content-Type"] = "application/json";
    opts.body = JSON.stringify(body);
  }
  const result = await fetch("/web-api?" + new URLSearchParams({op, ...args}), opts);
  if (!result.ok) {
    const problem = await result.json().catch(() => ({}));
    throw new Error(problem.error || "Requête refusée (" + result.status + ")");
  }
  if (op === "generate") return result;
  const data = await result.json();
  if (data.error) throw new Error(data.error);
  return data;
}
function action(fn, target = "notice") {
  return async ev => {
    if (ev) ev.preventDefault();
    $(target).textContent = "";
    try { await fn(); } catch (e) { $(target).textContent = e.message; }
  };
}
function inline(target, str) {
  const tokens = /(`[^`\n]+`|\*\*[^*\n]+\*\*|\*[^*\n]+\*|\[[^\]\n]+\]\(https?:\/\/[^\s)]+\))/g;
  let end = 0;
  for (const match of str.matchAll(tokens)) {
    target.append(str.slice(end, match.index));
    const part = match[0];
    if (part.startsWith("`")) target.append(node("code", part.slice(1, -1)));
    else if (part.startsWith("**")) target.append(node("strong", part.slice(2, -2)));
    else if (part.startsWith("*")) target.append(node("em", part.slice(1, -1)));
    else {
      const split = part.indexOf("](");
      const link = node("a", part.slice(1, split));
      let url;
      try { url = new URL(part.slice(split + 2, -1)); } catch (_) { /* malformed link */ }
      if (url && (url.protocol === "https:" || url.protocol === "http:")) {
        link.href = url.href;
        link.rel = "noopener noreferrer";
        link.target = "_blank";
        target.append(link);
      } else target.append(part);
    }
    end = match.index + part.length;
  }
  target.append(str.slice(end));
}
function markdown(target, str) {
  const lines = str.split(/\r?\n/);
  for (let i = 0; i < lines.length; ++i) {
    const line = lines[i];
    if (!line.trim()) continue;
    if (/^\s*```/.test(line)) {
      const code = [];
      while (++i < lines.length && !/^\s*```/.test(lines[i])) code.push(lines[i]);
      const pre = node("pre");
      pre.append(node("code", code.join("\n")));
      target.append(pre);
      continue;
    }
    const heading = /^(#{1,6})\s+(.+)$/.exec(line);
    const bullet = /^[ \t]*(?:[-*+]\s+|\d+\.\s+)(.*)$/;
    if (bullet.test(line)) {
      const ordered = /^\s*\d+\./.test(line);
      const list = node(ordered ? "ol" : "ul");
      do {
        const li = node("li");
        inline(li, lines[i].match(bullet)[1]);
        list.append(li);
        ++i;
      } while (i < lines.length && bullet.test(lines[i]) && /^\s*\d+\./.test(lines[i]) === ordered);
      --i;
      target.append(list);
      continue;
    }
    const quote = /^>\s?/.test(line);
    const block = node(heading ? "h" + Math.min(6, heading[1].length + 1) : quote ? "blockquote" : "p");
    inline(block, heading ? heading[2] : quote ? line.replace(/^>\s?/, "") : line);
    target.append(block);
  }
}
function appendMessage(m) {
  const article = node("article", "", "message " + m.role);
  if (m.role === "assistant" && m.thought) {
    const detail = node("details");
    detail.append(node("summary", "Raisonnement"));
    const thought = node("div");
    markdown(thought, m.thought);
    detail.append(thought); article.append(detail);
  }
  if (m.role === "assistant" || m.role === "summary") markdown(article, m.text || "");
  else article.textContent = m.text || "";
  messages.append(article);
  return article;
}
function bottom() { messages.scrollTop = messages.scrollHeight; }
function sidebar(open) {
  $("sidebar").classList.toggle("open", open);
  $("history-toggle").setAttribute("aria-expanded", String(open));
}
function controls() {
  const locked = sending || state.busy;
  $("new").disabled = !!locked;
  $("delete").disabled = !!locked;
  $("delete").hidden = !current;
  $("send").disabled = !!locked || !state.ready;
  $("send").hidden = sending || (state.running && state.conversation === current);
  $("stop").hidden = !sending && (!state.running || state.conversation !== current);
  $("load").disabled = !!locked || !$("models").value;
  $("unload").disabled = !!locked || !state.ready;
}
function metrics() {
  const r = state.resources || {};
  const unit = n => (n / 1073741824).toFixed(1);
  const resource = (label, used, total) => total ? label + " " + unit(used) + " / " + unit(total) + " Gio" : label + " —";
  $("metrics").textContent = [
    speed === null ? "" : speed.toFixed(1) + " tok/s",
    resource("RAM", r.ramUsed, r.ram), resource("VRAM", r.vramUsed, r.vram)
  ].filter(Boolean).join(" · ");
}
function setting(id, fallback) {
  try { return sessionStorage.getItem("shinka-" + id) || fallback; }
  catch (_) { return fallback; }
}
function setDefault(id, fallback) {
  const elt = $(id);
  if (elt.dataset.ready) return;
  elt.value = setting(id, fallback);
  elt.dataset.ready = "1";
  elt.addEventListener("change", () => {
    try { sessionStorage.setItem("shinka-" + id, elt.value); } catch (_) { /* private browsing */ }
  });
}
async function status() {
  state = await api("status");
  $("model-name").textContent = state.ready ? state.model : state.busy ? "Moteur occupé" : "Moteur arrêté";
  const models = $("models");
  const previous = models.value;
  const list = state.models || [];
  const signature = JSON.stringify(list);
  if (models.dataset.signature !== signature) {
    models.replaceChildren(...list.map(m => {
      const opt = node("option", m.label); opt.value = m.id; return opt;
    }));
    models.value = list.some(m => String(m.id) === previous) ? previous : String(state.profile);
    if (models.selectedIndex < 0 && list.length) models.selectedIndex = 0;
    models.dataset.signature = signature;
  }
  setDefault("reasoning", state.reasoning || "auto");
  setDefault("temperature", state.temperature ?? 0.7);
  setDefault("tokens", 512);
  $("tokens").max = Math.max(1, Math.floor(state.context / 2) || 65536);
  controls(); metrics();
}
let historyRequest = 0;
async function history() {
  const stamp = ++historyRequest;
  const data = await api("history", {query: $("history-query").value});
  if (stamp !== historyRequest) return;
  $("history").replaceChildren(...data.rows.map(row => {
    const button = node("button", row.title);
    button.title = row.title;
    button.setAttribute("aria-current", String(row.id === current));
    button.onclick = action(async () => { if (!sending) await open(row.id); });
    return button;
  }));
}
let openRequest = 0;
async function open(id, refreshHistory = true) {
  const stamp = ++openRequest;
  const data = await api("discussion", {id});
  if (stamp !== openRequest) return;
  current = id; $("title").textContent = data.title;
  messages.replaceChildren();
  speed = null;
  for (const m of data.messages) {
    appendMessage(m);
    if (typeof m.tps === "number") speed = m.tps;
  }
  bottom(); sidebar(false); controls(); metrics();
  if (refreshHistory) await history();
}
async function fresh() {
  const result = await api("new", {}, {});
  await open(result.id);
  return result.id;
}
async function readStream(response, callback) {
  if (!response.body?.getReader) {
    (await response.text()).split("\n").filter(Boolean).forEach(line => callback(JSON.parse(line)));
    return;
  }
  const reader = response.body.getReader(), decoder = new TextDecoder();
  let pending = "";
  for (;;) {
    const part = await reader.read();
    pending += decoder.decode(part.value, {stream: !part.done});
    const lines = pending.split("\n");
    pending = lines.pop();
    for (const line of lines) if (line) callback(JSON.parse(line));
    if (part.done) break;
  }
  if (pending) callback(JSON.parse(pending));
}
async function send() {
  const text = $("prompt").value.trim();
  if (!text || sending) return;
  sending = true;
  controls();
  let id = current, problem = "", accepted = false, done = false;
  try {
    if (!id) id = await fresh();
    const result = await api("generate", {}, {id, text, tokens: Number($("tokens").value),
      reasoning: $("reasoning").value, temperature: Number($("temperature").value)});
    accepted = true;
    $("prompt").value = "";
    appendMessage({role:"user", text});
    const block = appendMessage({role:"assistant", text:""});
    let response = "", thought = "";
    await readStream(result, event => {
      const follow = messages.scrollHeight - messages.clientHeight - messages.scrollTop < 80;
      if (event.title) $("title").textContent = event.title;
      if (event.text || event.thought) {
        response += event.text || "";
        thought += event.thought || "";
        block.textContent = response || (thought ? "Raisonnement…" : "");
      }
      if (event.stats) { speed = Number(event.stats.tps || 0); metrics(); }
      if (event.done) { done = true; problem = event.error || (event.reason === "length" ? "Limite de réponse atteinte." : ""); }
      if (follow) bottom();
    });
    if (!done) throw new Error("Flux interrompu. La réponse peut continuer sur Shinka.");
  } catch (e) { problem = e.message; }
  finally {
    if (accepted && done) {
      try { await open(id); } catch (e) { problem ||= e.message; }
    }
    sending = false;
    await status().catch(() => { state = {}; });
    controls();
    $("notice").textContent = problem;
  }
}
let memoryRequest = 0;
async function memory() {
  const stamp = ++memoryRequest;
  const data = await api("memory", {query:$("memory-query").value,offset:memoryOffset});
  if (stamp !== memoryRequest) return;
  $("memories").replaceChildren(...data.rows.map(m => {
    const article = node("article",m.content);
    article.append(node("small",[m.category,m.status,m.source].filter(Boolean).join(" · ")));
    return article;
  }));
  if (!data.rows.length) $("memories").append(node("p","Aucun souvenir."));
  $("memory-prev").disabled = memoryOffset === 0;
  $("memory-next").disabled = data.rows.length < 100;
}
function debounce(fn) {
  let timer;
  return () => { clearTimeout(timer); timer = setTimeout(fn, 220); };
}
$("history-toggle").onclick = () => sidebar(!$("sidebar").classList.contains("open"));
$("new").onclick = action(fresh);
$("delete").onclick = action(async () => {
  if (!current || !confirm("Supprimer cette discussion ?")) return;
  await api("delete", {}, {id:current});
  current = ""; messages.replaceChildren(); $("title").textContent = "Discussion";
  speed = null; metrics(); controls(); await history();
});
$("history-query").oninput = debounce(action(history));
$("composer").onsubmit = action(send);
$("stop").onclick = action(async () => {
  await api("stop", {}, {id:current});
  if (!sending && current) { await status(); await open(current); }
});
$("settings-open").onclick = action(async () => {
  await status(); $("settings-notice").textContent = ""; $("settings").showModal();
});
$("models").onchange = controls;
async function model(profile) {
  await api("model", {}, {profile});
  $("settings-notice").textContent = profile ? "Chargement demandé." : "Déchargement demandé.";
  await status();
}
$("load").onclick = action(() => model(Number($("models").value)), "settings-notice");
$("unload").onclick = action(() => model(0), "settings-notice");
$("memory-open").onclick = action(async () => {
  memoryOffset = 0; await memory(); $("memory").showModal();
});
$("memory-query").oninput = debounce(action(async () => { memoryOffset = 0; await memory(); }));
$("memory-prev").onclick = action(async () => { memoryOffset = Math.max(0, memoryOffset - 100); await memory(); });
$("memory-next").onclick = action(async () => { memoryOffset += 100; await memory(); });
controls();
action(async () => { await status(); await history(); })();
setInterval(() => {
  if (!document.hidden)
    status().catch(() => { state = {}; controls(); $("notice").textContent = "Shinka est inaccessible."; });
}, 4000);
