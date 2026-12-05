// The calculator: the form's values go to bilarem compiled to WebAssembly in this page
// (bilarem.wasm, three exports, no imports) and the answer is shown as text. Nothing is
// sent anywhere; the Content-Security-Policy allows no connection but to this site.
"use strict";

const EXAMPLE = {
  kind: "wind_onshore", rated_kw: "3000", installed_kw: "", inverter_kw: "", method: "simplified",
  start: "14.07.2026 10:00", end: "14.07.2026 11:00", direction: "negative", ramp_before: "0", ramp_after: "0",
  rows_csv: [
    "quarter;actual_kw;restriction;theoretical_kw;limit;instructed_kw",
    "14.07.2026 09:00;900;;1000;;", "14.07.2026 09:15;900;;1000;;",
    "14.07.2026 09:30;900;;1000;;", "14.07.2026 09:45;900;;1000;;",
    "14.07.2026 10:00;600;redispatch;2000;request;600", "14.07.2026 10:15;600;redispatch;2100;request;600",
    "14.07.2026 10:30;600;redispatch;3500;request;600", "14.07.2026 10:45;600;redispatch;1000;request;600",
  ].join("\n"),
  theirs_csv: [
    "Viertelstunde;Ausfallarbeit kWh", "14.07.2026 10:00;300,000", "14.07.2026 10:15;322,500",
    "14.07.2026 10:30;637,500", "14.07.2026 10:45;75,000",
  ].join("\n"),
};

// Next to this script: resolved now, while the script runs.
const MODULE = new URL("bilarem.wasm", document.currentScript.src);
const $ = (id) => document.getElementById(id);
let engine = null;
const urls = [];

async function load() {
  const { instance } = await WebAssembly.instantiateStreaming(fetch(MODULE), {});
  return instance.exports;
}

function call(request) {
  const bytes = new TextEncoder().encode(JSON.stringify(request));
  const ptr = engine.input(bytes.length);
  new Uint8Array(engine.memory.buffer, ptr, bytes.length).set(bytes);
  const len = engine.run();
  const out = new Uint8Array(engine.memory.buffer, engine.output(), len);
  return JSON.parse(new TextDecoder().decode(out));
}

function decimal(value) {
  return value.trim().replace(",", ".");
}

function request(form) {
  const f = new FormData(form);
  const get = (k) => String(f.get(k) || "");
  const plant = { kind: get("kind"), rated_kw: decimal(get("rated_kw")) };
  if (decimal(get("installed_kw"))) plant.installed_kw = decimal(get("installed_kw"));
  if (plant.kind === "solar") plant.inverter_kw = decimal(get("inverter_kw"));
  return {
    plant, method: get("method"), start: get("start"), end: get("end"), direction: get("direction"),
    ramp_before: Number(get("ramp_before")) || 0, ramp_after: Number(get("ramp_after")) || 0,
    rows_csv: get("rows_csv"), theirs_csv: get("theirs_csv"),
  };
}

function download(id, text) {
  const url = URL.createObjectURL(new Blob(["﻿" + text], { type: "text/csv;charset=utf-8" }));
  urls.push(url);
  $(id).href = url;
}

function show(r) {
  urls.splice(0).forEach(URL.revokeObjectURL);
  if (r.error) {
    $("status").textContent = r.error;
    $("status").className = "status error";
    $("result").hidden = true;
    return;
  }
  $("status").textContent = "";
  $("status").className = "status";
  $("total").textContent = "· " + r.total_kwh + " kWh";
  $("trace").textContent = r.trace;
  download("csv-german", r.csv_german);
  download("csv-english", r.csv_english);
  $("comparison-block").hidden = r.comparison === null;
  $("comparison").textContent = r.comparison || "";
  $("result").hidden = false;
}

function solarOnly(form) {
  const solar = form.elements.kind.value === "solar";
  form.querySelectorAll(".solar-only").forEach((el) => { el.hidden = !solar; });
}

document.addEventListener("DOMContentLoaded", () => {
  const form = $("calc");
  solarOnly(form);
  form.elements.kind.addEventListener("change", () => solarOnly(form));
  form.querySelectorAll("input[type=file]").forEach((input) => {
    input.addEventListener("change", async () => {
      const file = input.files && input.files[0];
      if (file) form.elements[input.dataset.target].value = await file.text();
    });
  });
  $("example").addEventListener("click", () => {
    for (const [k, v] of Object.entries(EXAMPLE)) form.elements[k].value = v;
    solarOnly(form);
    if (engine) show(call(request(form)));
  });
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    if (engine) show(call(request(form)));
  });
  load().then((exports) => {
    engine = exports;
    $("status").textContent = "";
  }).catch(() => {
    $("status").textContent = "The calculator could not load in this browser.";
    $("status").className = "status error";
  });
});
