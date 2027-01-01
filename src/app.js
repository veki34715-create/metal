"use strict";
const $ = (q) => document.querySelector(q),
  all = (q) => [...document.querySelectorAll(q)];
const token = location.hash.slice(1) || sessionStorage.metal;
sessionStorage.metal = token;
history.replaceState(null, "", "/");
const esc = (s) =>
  String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
const media = (id) => "/media/" + token + "/" + id;
const time = (s) =>
  Math.floor(s / 60) + ":" + String(Math.floor(s % 60)).padStart(2, "0");
let state,
  items = [],
  cuts = [],
  layers = [],
  filter = "All",
  toastTimer,
  closed = false;
function toast(s) {
  clearTimeout(toastTimer);
  $("#toast").textContent = s;
  toastTimer = setTimeout(() => ($("#toast").textContent = ""), 5200);
}
async function api(cmd, params = {}) {
  const response = await fetch("/api", {
    method: "POST",
    headers: { "X-Metal": token },
    body: JSON.stringify({ cmd, ...params }),
  });
  const result = await response.json();
  if (!response.ok) throw Error(result.error);
  return result;
}
window.addEventListener("unhandledrejection", (event) =>
  toast(event.reason.message),
);
function tab(id) {
  all("section").forEach((el) => (el.hidden = el.id !== id));
  all("[data-tab]").forEach((el) =>
    el.classList.toggle("active", el.dataset.tab === id),
  );
  if (id !== "editor") $("#preview").pause();
  window.scrollTo(0, 0);
}
all("[data-tab]").forEach((el) => (el.onclick = () => tab(el.dataset.tab)));
all("#filters button").forEach(
  (el) =>
    (el.onclick = () => {
      filter = el.textContent;
      all("#filters button").forEach((button) =>
        button.classList.toggle("active", button === el),
      );
      cards();
    }),
);
async function refresh() {
  items = await api("list");
  const selected = $("#source").value;
  $("#source").innerHTML = items
    .filter((c) => c.kind === "video" && c.local)
    .map((c) => '<option value="' + c.id + '">' + esc(c.name) + "</option>")
    .join("");
  if (items.some((c) => c.id === selected)) $("#source").value = selected;
  cards();
}
function cards() {
  const query = $("#search").value.toLowerCase();
  const visible = items.filter(
    (c) =>
      [c.name, c.tags, c.game].join(" ").toLowerCase().includes(query) &&
      (filter === "All" ||
        (filter === "Auto clips" && c.auto) ||
        (filter === "Cloud" && c.link) ||
        (filter === "Sessions" && c.name === "Session") ||
        (filter === "Exports" && c.game === "Edit")),
  );
  $("#empty").hidden = !!items.length;
  $("#cards").innerHTML =
    visible
      .map((c) => {
        const thumb = c.thumbnail
          ? '<img loading="lazy" decoding="async" alt="" src="/thumbnail/' +
            token +
            "/" +
            c.id +
            '">'
          : esc(c.local ? c.kind.toUpperCase() : "CLOUD");
        return (
          '<button class="card" data-id="' +
          c.id +
          '"><div class="thumb">' +
          thumb +
          (c.auto ? "<b>Auto</b>" : "") +
          "<span>" +
          time(c.duration) +
          "</span></div><h3>" +
          esc(c.name) +
          "</h3><small>" +
          esc(c.game || "Desktop") +
          " · " +
          new Date(c.created * 1000).toLocaleString() +
          (c.link ? " · Cloud" : "") +
          "</small></button>"
        );
      })
      .join("") ||
    (!items.length ? "" : '<p class="muted">No matching clips.</p>');
  all(".card").forEach((el) => (el.onclick = () => detail(el.dataset.id)));
}
function init(s) {
  for (const el of all("form [name]")) {
    if (el.type === "checkbox") el.checked = s.settings[el.name];
    else el.value = s.settings[el.name];
  }
  $("#version").textContent = "Metal " + s.version + " · Releases ↗";
  $("#windowLabel").hidden = $("#windowHelp").hidden = s.os !== "windows";
  $("#presets").replaceChildren(
    ...s.presets.map(([name, width, fps, encoder]) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = name;
      button.title = width + " px · " + fps + " fps";
      button.onclick = () => {
        for (const [key, value] of Object.entries({ width, fps, encoder }))
          $('[name="' + key + '"]').value = value;
      };
      return button;
    }),
  );
  $("#audioHelp").textContent =
    s.os === "windows"
      ? "Use system for desktop sound or separate apps with game, Discord.exe, Spotify.exe, mic. Start apps before recording. Leave blank for silent video."
      : s.os === "macos"
        ? "Enter AVFoundation audio device indices, separated by commas. Use virtual devices for separate apps."
        : "Enter PulseAudio sources, separated by commas. Use separate sink monitors for each app.";
  $("#keyHelp").textContent = s.hotkey
    ? "F" +
      s.settings.hotkey +
      " saves a replay or adds a session bookmark, even with this page closed."
    : "Bind your system shortcut to metal clip for background capture.";
  $("#emptyText").textContent =
    "Start recording and " +
    (s.hotkey ? "press F" + s.settings.hotkey : "choose Save replay") +
    " to keep your last " +
    s.settings.seconds +
    " seconds. Or import a clip to start editing.";
  $("#profile").hidden = !s.settings.cloud;
  $("#profile").href = s.settings.cloud.replace(/\/$/, "") + "/profile";
}
async function poll() {
  if (closed) return;
  try {
    const s = await api("state");
    if (!state || state.hotkey !== s.hotkey) init(s);
    const changed =
      !state || s.message !== state.message || s.jobs !== state.jobs;
    if (state && s.message !== state.message && s.message) toast(s.message);
    state = s;
    $("#status").textContent = s.recording
      ? (s.game || "Recording") + " · " + time(s.seconds)
      : "Standby";
    $("#status").classList.toggle("live", s.recording);
    $("#switch").textContent = s.recording
      ? "Stop recording"
      : "Start recording";
    $("#space").textContent =
      (s.free_mb / 1024).toFixed(1) +
      " GB available · Recording stops at your reserve.";
    $("#shot").disabled = !s.recording || !s.seconds;
    $("#clip").disabled = !s.recording;
    $("#clip").innerHTML =
      (s.settings.session ? "Bookmark" : "Save replay") +
      (s.hotkey ? " &nbsp;<kbd>F" + s.settings.hotkey + "</kbd>" : "");
    $("#live").textContent = s.jobs
      ? s.jobs + " processing"
      : s.settings.session
        ? "Full session"
        : s.settings.seconds + "s replay";
    $("#log").textContent = [s.message, s.warnings].filter(Boolean).join("\n");
    if (changed) await refresh();
  } catch (e) {
    $("#status").textContent = "Disconnected · reopen Metal";
    if (!state) toast(e.message);
  }
  if (!closed) setTimeout(poll, 1500);
}
function toggle() {
  return api(state.recording ? "stop" : "start");
}
async function quit() {
  if (
    state.recording &&
    !confirm(
      "Stop capture and quit Metal? Unsaved replay history will be discarded.",
    )
  )
    return;
  await api("quit");
  closed = true;
  document.body.innerHTML =
    "<main><h1>Metal is closed</h1><p>You can close this tab.</p></main>";
}
async function settings(e) {
  e.preventDefault();
  const values = { ...state.settings };
  for (const el of e.target.querySelectorAll("[name]")) {
    values[el.name] =
      el.type === "checkbox"
        ? el.checked
        : el.type === "number"
          ? Number(el.value)
          : el.name === "session"
            ? el.value === "true"
            : el.value.trim();
  }
  await api("settings", { settings: values });
  state.settings = values;
  init(state);
  toast("Settings saved");
}
async function gsi(game = "cs2") {
  const { config } = await api("integration", { game });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([config]));
  a.download = "gamestate_integration_metal.cfg";
  a.click();
  URL.revokeObjectURL(a.href);
}
async function copy(s) {
  await navigator.clipboard.writeText(s);
  toast("Copied");
}
$("#medal").onchange = $("#files").onchange = async (e) => {
  const migrate = e.target.id === "medal";
  const files = Array.from(e.target.files).filter(
    (f) => !migrate || /\.mp4$/i.test(f.name),
  );
  e.target.value = "";
  if (
    migrate &&
    (!files.length ||
      !confirm(
        "Copy " +
          files.length +
          " MP4 files to Metal? Originals stay in place. No cloud uploads.",
      ))
  )
    return;
  let added = 0,
    failed = 0;
  for (const file of files) {
    const name = Array.from(new TextEncoder().encode(file.name), (b) =>
      b.toString(16).padStart(2, "0"),
    ).join("");
    toast("Importing " + file.name);
    const r = await fetch("/import", {
      method: "POST",
      headers: {
        "X-Metal": token,
        "X-Name": name,
        "X-Medal": migrate ? "1" : "0",
        "X-Modified": String(Math.floor(file.lastModified / 1000)),
      },
      body: file,
    });
    if (!migrate && !r.ok) throw Error((await r.json()).error);
    if (migrate) {
      if (!r.ok) failed++;
      else if ((await r.json()).message === "Imported from Medal") added++;
    }
  }
  if (migrate) {
    await refresh();
    toast(
      added +
        " imported · " +
        (files.length - added - failed) +
        " duplicates · " +
        failed +
        " failed",
    );
  }
};
const find = (id) => items.find((c) => c.id === id);
const dialog = $("#detail");
dialog.onclose = () => dialog.replaceChildren();
function detail(id) {
  const c = find(id);
  const preview =
    c.local && c.kind !== "sticker"
      ? '<video src="' + media(id) + '" controls></video>'
      : c.local
        ? '<img style="max-width:100%" alt="Image preview" src="' +
          media(id) +
          '">'
        : "";
  dialog.innerHTML =
    '<div class="row"><h2 class="spacer">' +
    esc(c.name) +
    '</h2><button id="close">Close</button></div>' +
    preview +
    '<div class="row" id="marks"></div><div class="grid"><label>Name<input id="rename" value="' +
    esc(c.name) +
    '"></label><label>Tags<input id="tags" value="' +
    esc(c.tags) +
    '"></label></div>' +
    '<div class="row"><button id="save">Save details</button><button class="primary" id="add">Add to editor</button><button id="download">' +
    (c.local ? "Free local space" : "Download") +
    "</button></div>" +
    '<div class="row" id="share"><select id="expiry" style="width:auto"><option value="14">14-day link</option><option value="0">Permanent link</option></select><label class="check"><input id="public" type="checkbox">Post to profile</label><button id="upload">Upload &amp; share</button></div><div id="link" class="row"></div>';
  if (c.local) {
    const download = document.createElement("a");
    download.textContent = "Save file";
    download.href = media(id);
    download.download =
      c.kind === "sticker"
        ? c.name + (c.name === "Screenshot" ? ".png" : "")
        : c.name + ".mp4";
    $("#link").append(download);
    if (c.kind === "video" && state.settings.webhook) {
      const send = document.createElement("button");
      send.textContent = "Send to Discord";
      send.onclick = async () => {
        if (confirm("Send this video to the configured Discord channel?")) {
          await api("discord", { id });
          dialog.close();
        }
      };
      $("#link").append(send);
    }
  }
  $("#close").onclick = () => dialog.close();
  $("#add").hidden = !c.local;
  $("#add").onclick = () => {
    dialog.close();
    tab("editor");
    if (c.kind === "video") addCut(id);
    else addLayer(id);
  };
  $("#save").onclick = async () => {
    await api("tag", { id, name: $("#rename").value, tags: $("#tags").value });
    dialog.close();
    await refresh();
  };
  $("#download").hidden = !c.link;
  $("#download").onclick = async () => {
    if (
      c.local &&
      !confirm("Remove the local copy after verifying the cloud upload?")
    )
      return;
    await api(c.local ? "free" : "download", { id });
    dialog.close();
  };
  $("#share").hidden = !c.local || c.kind !== "video";
  $("#upload").onclick = async () => {
    if (!state.settings.cloud) {
      dialog.close();
      tab("sharing");
      return;
    }
    await api("upload", {
      id,
      days: Number($("#expiry").value),
      public: $("#public").checked,
    });
    dialog.close();
    toast("Uploading · reopen the clip to copy the link");
  };
  if (c.link) {
    const link = document.createElement("button");
    link.textContent =
      c.expires && c.expires < Date.now() / 1000
        ? "Link expired"
        : "Copy viewing link";
    link.onclick = () => copy(c.link);
    $("#link").append(link);
  }
  for (const m of c.marks) {
    const b = document.createElement("button");
    b.textContent = time(m.time) + " " + m.name;
    b.onclick = () => {
      if (dialog.querySelector("video"))
        dialog.querySelector("video").currentTime = m.time;
    };
    $("#marks").append(b);
  }
  dialog.showModal();
}
function addCut(id) {
  const c = find(id);
  if (!c) return toast("Import or record a video first");
  cuts.push({
    id,
    start: 0,
    end: c.duration,
    speed: 1,
    volumes: c.tracks.map(() => 1),
  });
  draw();
  preview(cuts.length - 1);
}
function duration() {
  return cuts.reduce((sum, c) => sum + (c.end - c.start) / c.speed, 0);
}
function addLayer(id = "") {
  layers.push({
    id,
    text: "",
    start: 0,
    end: duration() || 5,
    x: 8,
    y: 75,
    size: id ? 200 : 48,
    color: "#ffffff",
    volume: 1,
    animate: false,
  });
  draw();
}
function preview(i) {
  const c = cuts[i],
    p = $("#preview");
  p.src = media(c.id);
  p.currentTime = c.start;
  p.playbackRate = c.speed;
  p.ontimeupdate = () => {
    if (p.currentTime >= c.end && !p.paused) p.pause();
  };
}
function field(parent, obj, key, title, type = "number") {
  const label = document.createElement("label");
  label.textContent = title;
  const input = document.createElement("input");
  input.type = type;
  if (type === "checkbox") {
    input.checked = obj[key];
    label.className = "check";
  } else input.value = obj[key];
  if (type === "number") input.step = "any";
  input.onchange = () => {
    obj[key] =
      type === "checkbox"
        ? input.checked
        : type === "number"
          ? Number(input.value)
          : input.value;
    timeline();
  };
  label.append(input);
  parent.append(label);
}
function timeline() {
  $("#timeline").replaceChildren();
  cuts.forEach((cut, i) => {
    const b = document.createElement("button");
    const seconds = (cut.end - cut.start) / cut.speed;
    b.style.flex = String(seconds);
    b.textContent = i + 1 + " · " + seconds.toFixed(1) + "s";
    b.onclick = () => preview(i);
    $("#timeline").append(b);
  });
}
function draw() {
  timeline();
  for (const [array, container] of [
    [cuts, $("#cuts")],
    [layers, $("#layers")],
  ]) {
    container.replaceChildren();
    array.forEach((item, i) => {
      const el = document.createElement("div");
      el.className = "panel";
      const cut = array === cuts;
      el.innerHTML =
        '<div class="row"><h3 class="spacer">' +
        (cut
          ? "Cut " + (i + 1) + " · " + esc(find(item.id).name)
          : "Layer " + (i + 1)) +
        '</h3><button class="up">Move up</button><button class="remove">Remove</button></div><div class="compact"></div>';
      el.querySelector(".remove").onclick = () => {
        array.splice(i, 1);
        draw();
        if (!cuts.length) $("#preview").removeAttribute("src");
      };
      el.querySelector(".up").disabled = i === 0;
      el.querySelector(".up").onclick = () => {
        array.splice(i - 1, 0, array.splice(i, 1)[0]);
        draw();
      };
      const fields = el.querySelector(".compact");
      field(fields, item, "start", "Start (s)");
      field(fields, item, "end", "End (s)");
      if (cut) {
        field(fields, item, "speed", "Speed ×");
        find(item.id).tracks.forEach((name, j) =>
          field(fields, item.volumes, j, name + " · gain ×"),
        );
        const buttons = document.createElement("div");
        buttons.className = "row";
        for (const [label, action] of [
          ["Preview", () => preview(i)],
          [
            "Set in",
            () => {
              item.start = $("#preview").currentTime;
              draw();
            },
          ],
          [
            "Set out",
            () => {
              item.end = $("#preview").currentTime;
              draw();
            },
          ],
          [
            "Split here",
            () => {
              const t = $("#preview").currentTime;
              if (t <= item.start || t >= item.end)
                return toast("Seek inside the cut first");
              cuts.splice(i + 1, 0, {
                ...item,
                volumes: [...item.volumes],
                start: t,
              });
              item.end = t;
              draw();
            },
          ],
        ]) {
          const b = document.createElement("button");
          b.textContent = label;
          b.onclick = () => {
            if (
              label !== "Preview" &&
              !$("#preview").src.endsWith(media(item.id))
            )
              return toast("Preview this cut first");
            action();
          };
          buttons.append(b);
        }
        el.append(buttons);
      } else {
        const source = document.createElement("select");
        source.innerHTML =
          '<option value="">Caption</option>' +
          items
            .filter((c) => c.local)
            .map(
              (c) =>
                '<option value="' + c.id + '">' + esc(c.name) + "</option>",
            )
            .join("");
        source.value = item.id;
        source.onchange = () => {
          item.id = source.value;
          draw();
        };
        el.prepend(source);
        if (find(item.id)?.kind === "audio")
          field(fields, item, "volume", "Gain ×");
        else {
          if (!item.id) {
            field(fields, item, "text", "Text", "text");
            field(fields, item, "color", "Color", "color");
          }
          field(fields, item, "x", "Left %");
          field(fields, item, "y", "Top %");
          field(fields, item, "size", "Size px");
          field(fields, item, "animate", "Slide in", "checkbox");
        }
      }
      container.append(el);
    });
  }
}
function resetEdit() {
  cuts = [];
  layers = [];
  $("#preview").removeAttribute("src");
  draw();
}
async function render() {
  if (!cuts.length) return toast("Add a clip to the timeline");
  await api("edit", {
    edit: {
      name: $("#name").value,
      cuts,
      layers,
      format: $("#format").value,
      effect: $("#effect").value,
      watermark: $("#watermark").checked,
      outro: $("#outro").checked,
    },
  });
  toast("Rendering to your library");
}
let recognition;
function speech() {
  const Engine = window.SpeechRecognition || window.webkitSpeechRecognition;
  if (!Engine)
    return toast("Speech recognition is unavailable in this browser");
  if (recognition) {
    const old = recognition;
    recognition = null;
    old.stop();
    $("#voice").textContent = "Voice off";
    return;
  }
  if (
    !confirm(
      "Listen for “clip that” while this tab is open? Your browser may use an online recognition service.",
    )
  )
    return;
  const r = new Engine();
  r.lang = "en-US";
  r.continuous = true;
  r.onresult = (e) => {
    for (let i = e.resultIndex; i < e.results.length; i++)
      if (e.results[i].isFinal && /clip that/i.test(e.results[i][0].transcript))
        api("clip");
  };
  r.onerror = (e) => {
    if (e.error !== "no-speech") {
      recognition = null;
      $("#voice").textContent = "Voice off";
      toast("Voice: " + e.error);
    }
  };
  r.onend = () => {
    if (recognition === r) r.start();
  };
  recognition = r;
  r.start();
  $("#voice").textContent = "Listening…";
}
poll();
