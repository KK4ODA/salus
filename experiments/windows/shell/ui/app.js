const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

// DISCLAIMER.md uses headings and paragraphs only.
function show(text) {
  for (const block of text.split(/\n{2,}/)) {
    const heading = block.match(/^(#+) (.*)/);
    const tag = !heading ? "p" : heading[1].length === 1 ? "h2" : "h3";
    const element = document.createElement(tag);
    element.textContent = heading ? heading[2] : block.trim();
    if (element.textContent) $("text").append(element);
  }
}

function home(acceptedAt) {
  const day = new Date(acceptedAt).toLocaleDateString([], { dateStyle: "long" });
  $("when").textContent = `You accepted the disclaimer on ${day}.`;
  $("first-run").hidden = true;
  $("home").hidden = false;
}

const failed = () => {
  $("error").textContent = "Salus could not save your answer. Check that your disk is not full, then try again.";
};

$("agree").onchange = (e) => ($("continue").disabled = !e.target.checked);
$("quit").onclick = () => invoke("quit");
$("continue").onclick = () =>
  invoke("accept").then(() => invoke("start")).then((s) => home(s.accepted_at)).catch(failed);

invoke("start").then((s) => {
  if (s.accepted_at) return home(s.accepted_at);
  show(s.text);
  $("first-run").hidden = false;
  $("text").focus();
}).catch((why) => {
  $("why").textContent = String(why);
  $("broken").hidden = false;
});
