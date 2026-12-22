const t = (key, subs) => chrome.i18n.getMessage(key, subs) || key;
const status = document.getElementById("status");
const code = document.getElementById("code");

for (const el of document.querySelectorAll("[data-i18n]")) {
  el.textContent = t(el.dataset.i18n);
}
for (const el of document.querySelectorAll("[data-i18n-placeholder]")) {
  el.placeholder = t(el.dataset.i18nPlaceholder);
}

function show(text, cls) {
  status.textContent = text;
  status.className = cls;
}

async function check() {
  const { port, token } = await chrome.storage.local.get(["port", "token"]);
  if (!port || !token) return show(t("popupNotPaired"), "bad");
  code.value = `${port}-${token}`;
  try {
    const res = await fetch(`http://127.0.0.1:${port}/ping`, { headers: { "X-OrangeLink-Token": token } });
    if (res.status === 401) return show(t("popupBadToken"), "bad");
    if (!res.ok) return show(t("errResponse", [String(res.status)]), "bad");
    const info = await res.json();
    show(t("popupConnected", [info.version]), "ok");
    chrome.runtime.sendMessage({ type: "refresh-menus" }).catch(() => {});
  } catch {
    show(t("errUnreachable"), "bad");
  }
}

document.getElementById("save").addEventListener("click", async () => {
  const match = code.value.trim().match(/^(\d{1,5})-([0-9a-f]{32})$/i);
  const port = Number(match?.[1]);
  if (!match || port < 1 || port > 65535) return show(t("popupBadFormat"), "bad");
  // OrangeLink compares the token as it wrote it, in lowercase.
  await chrome.storage.local.set({ port, token: match[2].toLowerCase() });
  check();
});

document.getElementById("yt").addEventListener("click", async () => {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  await chrome.runtime.sendMessage({ type: "yt-page", url: tab?.url });
  window.close();
});

check();
