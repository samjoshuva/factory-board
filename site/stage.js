// The hero simulation. One card goes from plan to merge, and the visitor's answers change the route.
// Everything here is sample work. The rules are the app's own: plans wait if asked to, failed checks go
// back to Building, a database change stops first, and merging is always the visitor's click.
const $ = (id) => document.getElementById(id);
const stage = $("stage");
const said = $("said");
const asks = $("asks");
const evidence = $("evidence");
const planFirst = $("plan-first");
const tabs = [...stage.querySelectorAll("[data-job]")];
const stations = [...stage.querySelectorAll(".line-track li:not(.token)")];
const tokenIcon = stage.querySelector(".token use");
const PLAN = 0, BUILD = 1, PROVE = 2, REVIEW = 3, MERGE = 4;

const el = (tag, className, ...children) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.append(...children);
  return node;
};
const icon = (name) => {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "i");
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#${name}`);
  svg.append(use);
  return svg;
};

// What the visitor sees on the right.
const panel = (title, aside, ...body) =>
  evidence.replaceChildren(el("div", "ev-head", el("span", "", title), el("span", "", aside)), el("div", "ev-body", ...body));

const showPlan = (steps, note) => {
  const list = el("ol", "plan tick", ...steps.map((s) => el("li", "", s)));
  if (note) list.append(el("li", "yours", note));
  panel("Plan", "Nothing is built yet", list);
};
// A line that starts with + or - is drawn as added or removed.
const showCode = (file, code) => {
  const kind = { "+": "add", "-": "del" };
  panel(file, "Separate copy", el("pre", "code tick", ...code.map((l) => el("span", kind[l[0]] ?? "", l || " "))));
};
const showChecks = (names) => {
  const rows = names.map((n) => el("li", "", el("span", "dot"), el("span", "", n)));
  panel("Checks", "Run by the board", el("ul", "checks", ...rows));
  return (i, state, why) => {
    rows[i].className = state;
    rows[i].firstChild.replaceChildren(icon({ run: "spin", pass: "ok", bust: "no" }[state]));
    if (why) rows[i].append(el("small", "", why));
  };
};
const showVersus = () => {
  const side = (cls, n, title, text) => el("div", cls, el("strong", "", n), el("div", "", el("b", "", title), el("span", "", text)));
  panel("Proof", "The same test, run twice", el("div", "versus",
    side("bad", "2", "orders without the change", "The test fails."),
    side("good", "1", "order with the change", "The test passes.")));
};
const showCompare = (job) => {
  const offer = (name, price, extra) => el("div", "", name, el("b", "", price), ...(extra ? [el("s", "", extra)] : []), el("u", "", `Choose ${name}`));
  const before = el("div", "shot before", el("h4", "", "Pricing information"),
    el("p", "", "Our Solo plan is billed at 108 per year, which is equal to 9 per month, and our Team plan is billed at 288 per year, which is equal to 24 per month for each workspace. To choose a plan, write to us and say which one you would like. Prices do not include tax. You can change your plan later by writing to us again."));
  const after = el("div", "shot after", el("h4", "", "Pick a plan"),
    el("div", "offers", offer("Solo", "$9", job.noted && "$108 a year"), offer("Team", "$24", job.noted && "$288 a year")));
  const range = el("input");
  Object.assign(range, { type: "range", min: 0, max: 100, value: 36 });
  range.setAttribute("aria-label", "Drag to compare before and after");
  const box = el("div", "compare", before, after, range, el("span", "tag l", "Before"), el("span", "tag r", "After"));
  const cut = () => box.style.setProperty("--cut", `${range.value}%`);
  range.addEventListener("input", cut);
  cut();
  panel("Proof", "Drag to compare", box);
};
const showBars = (job) => {
  const now = job.allowed ? 180 : 310;
  const bar = (cls, title, ms) => {
    const fill = el("i");
    fill.style.setProperty("--w", (ms / 1240) * 100);
    return el("div", cls, el("p", "", title, el("strong", "", `${ms.toLocaleString("en")} ms`)), fill);
  };
  panel("Proof", "Opening the orders list", el("div", "bars", bar("", "Before", 1240), bar("good", "After", now)));
};

const JOBS = {
  bug: {
    title: "A double click sends the order twice",
    plan: ["Find where the order is sent.", "Ignore the second click while one is sending.", "Add a test that clicks twice."],
    planNote: "Show “Sending” on the button too.",
    file: "checkout.ts",
    code: ["  async function placeOrder(cart) {", "-   await send(cart)", "+   if (sending) return", "+   sending = true", "+   await send(cart)", "  }"],
    checks: ["Two clicks make one order", "You can order again after an error", "Everything that worked before"],
    fails: { at: 1, why: "The button stays stuck after an error." },
    fix: ["  async function placeOrder(cart) {", "    if (sending) return", "    sending = true", "-   await send(cart)", "+   try { await send(cart) }", "+   finally { sending = false }", "  }"],
    proof: showVersus,
    back: { ask: "Also cover the Enter key", code: ["  form.onsubmit = (event) => {", "+   event.preventDefault()", "+   placeOrder(cart)", "  }"] },
  },
  page: {
    title: "Nobody can read the pricing page",
    plan: ["Put each price in large type.", "Give each plan one button.", "Take pictures before and after."],
    planNote: "Keep the prices as they are.",
    file: "pricing.tsx",
    code: ["  <section>", "-   <p>{longText}</p>", "+   <h1>Pick a plan</h1>", "+   {plans.map(plan =>", "+     <Plan price={plan.price} />)}", "  </section>"],
    checks: ["Each price shows without scrolling", "It fits on a phone", "The prices are unchanged"],
    fails: { at: 1, why: "The second plan is cut off at 375 px." },
    fix: ["  .plans {", "    display: grid;", "-   grid-template-columns: 1fr 1fr;", "+   grid-template-columns:", "+     repeat(auto-fit, minmax(9rem, 1fr));", "  }"],
    proof: showCompare,
    back: { ask: "Show the yearly price too", code: ["  <Plan price={plan.price}>", "+   <small>{plan.yearly} a year</small>", "  </Plan>"] },
  },
  speed: {
    title: "The orders list is slow to open",
    plan: ["Time it as it is now.", "Find the slow part and fix it.", "Time it again, the same way."],
    planNote: "The order of the list must not change.",
    file: "orders.ts",
    code: ["  const orders = await db.orders.all()", "- for (const o of orders)", "-   o.customer = await find(o.customerId)", "+ const customers = await findAll(", "+   orders.map(o => o.customerId))"],
    gate: "create index orders_by_date on orders (created_at)",
    checks: ["The list shows the same orders", "It opens in under 400 ms", "Everything that worked before"],
    proof: showBars,
    back: { ask: "Load 50 at a time", code: ["- const orders = await db.orders.all()", "+ const orders = await db.orders", "+   .newestFirst()", "+   .limit(50)"] },
  },
};

// Starting a job stops the one before: a step that wakes up in an old run ends there.
let run = 0;
class Stopped extends Error {}

async function play(key) {
  const mine = ++run;
  const job = { ...JOBS[key], noted: false, allowed: true };
  const live = async (promise) => {
    const value = await promise;
    if (mine !== run) throw new Stopped();
    return value;
  };
  // Time only counts while the demo is on screen and not paused.
  const wait = async (ms) => {
    for (let left = ms; left > 0; ) {
      await live(new Promise((done) => setTimeout(done, 100)));
      if (!stage.matches(".paused, .away")) left -= 100;
    }
  };

  const say = (at, word, line, tone = "work") => {
    stage.dataset.at = at;
    stage.dataset.tone = tone;
    stations.forEach((s, i) => {
      s.className = i < at || word === "Done." ? "past" : i === at ? "now" : "";
      if (i === at) s.setAttribute("aria-current", "step");
      else s.removeAttribute("aria-current");
    });
    tokenIcon.setAttribute("href", `#${word === "Done." ? "ok" : { work: "spin", ask: "hand", fail: "back" }[tone]}`);
    stage.querySelector(".token").classList.toggle("spinning", tone === "work" && word !== "Done.");
    for (const [node, text] of [[$("word"), word], [$("line"), line]]) {
      if (node.textContent === text) continue;
      node.textContent = text;
      node.classList.remove("in");
      void node.offsetWidth;
      node.classList.add("in");
    }
  };
  // The first answer is the main one. Its countdown is a CSS animation, and it answers itself when that ends.
  // With reduced motion there is no animation, so the question waits. Keyboard focus waits beside the buttons while the card works.
  const ask = (...answers) =>
    live(new Promise((done) => {
      const buttons = answers.map((text, i) => {
        const b = el("button", i === 0 ? "yes" : "", text);
        b.type = "button";
        b.addEventListener("animationend", (event) => event.animationName === "answer" && b.click());
        b.addEventListener("click", () => {
          if (asks.contains(document.activeElement)) said.focus({ preventScroll: true });
          asks.replaceChildren();
          done(i);
        });
        return b;
      });
      asks.classList.remove("held");
      asks.replaceChildren(...buttons);
      if (document.activeElement === said) buttons[0].focus({ preventScroll: true });
    }));
  const check = async (failing) => {
    const mark = showChecks(job.checks);
    for (let i = 0; i < job.checks.length; i++) {
      mark(i, "run");
      await wait(850);
      if (failing && i === failing.at) {
        mark(i, "bust", failing.why);
        return false;
      }
      mark(i, "pass");
    }
    await wait(700);
    return true;
  };

  $("job").textContent = job.title;
  asks.replaceChildren();
  tabs.forEach((t) => t.setAttribute("aria-pressed", String(t.dataset.job === key)));

  say(PLAN, "Planning.", "Reading the project and writing a short plan.");
  showPlan(job.plan);
  await wait(2000);
  if (planFirst.checked) {
    say(PLAN, "Your call.", "Is this what you want? Nothing is built until you say so.", "ask");
    if ((await ask("Approve the plan", "Add a note")) === 1) {
      say(PLAN, "Planning.", "Adding your note to the plan.");
      showPlan(job.plan, job.planNote);
      await wait(2200);
      say(PLAN, "Your call.", "Your note is in. Ready when you are.", "ask");
      await ask("Approve the plan");
    }
  } else {
    say(PLAN, "Planning.", "You said plans can go ahead, so it does.");
    await wait(1800);
  }

  say(BUILD, "Building.", "Working in a separate copy of your project.");
  showCode(job.file, job.code);
  await wait(3000);

  if (job.gate) {
    say(BUILD, "Your call.", "It wants to change your real database, so it stopped.", "ask");
    panel("Stopped before it ran", "Database change", el("div", "gate", el("code", "", job.gate),
      el("p", "", "This changes the live database. Factory holds it until you answer."),
      el("p", "", "You can refuse, and it has to find another way.")));
    job.allowed = (await ask("Allow it once", "Refuse")) === 0;
    say(BUILD, "Building.", job.allowed ? "Allowed once. The next one will ask again." : "Refused. Finding a way without it.");
    showCode(job.allowed ? "migrations/0042.sql" : job.file,
      job.allowed ? [`+ create index orders_by_date`, "+   on orders (created_at)"] : ["+ // No database change: read each customer once", "+ const customers = new Map()", "+ for (const c of await findAll(ids))", "+   customers.set(c.id, c)"]);
    await wait(2800);
  }

  say(PROVE, "Checking.", "Running the checks you said matter.");
  if (!(await check(job.fails))) {
    say(PROVE, "Not yet.", "One check failed, so it goes back. You do nothing.", "fail");
    await wait(2800);
    say(BUILD, "Building.", "Fixing what the check found.");
    showCode(job.file, job.fix);
    await wait(3000);
    say(PROVE, "Checking.", "Running every check again, from the start.");
    await check();
  }

  let sentBack = false;
  for (;;) {
    say(REVIEW, "Reviewing.", "A second agent reads the change. It can only say no.");
    job.proof(job);
    await wait(2600);
    say(MERGE, "Your call.", sentBack ? "Your change is in, and proved again." : "Here is the proof. Look, then decide.", "ask");
    const answer = sentBack ? await ask("Merge it") : await ask("Merge it", job.back.ask);
    if (answer === 0) break;
    sentBack = true;
    job.noted = true;
    say(BUILD, "Building.", "Sent back with your words.");
    showCode(job.file, job.back.code);
    await wait(2800);
    say(PROVE, "Checking.", "Running every check again, from the start.");
    await check();
  }

  say(MERGE, "Done.", "Merged by you, with the proof attached.");
  const order = Object.keys(JOBS);
  const next = order[(order.indexOf(key) + 1) % order.length];
  const label = tabs.find((t) => t.dataset.job === next).textContent;
  await ask(`Next: ${label.toLowerCase()}`, "Run it again").then((i) => start(i === 0 ? next : key));
}

const start = (key) => {
  play(key).catch((error) => {
    if (!(error instanceof Stopped)) throw error;
  });
};

tabs.forEach((t) => t.addEventListener("click", () => start(t.dataset.job)));
showPlan(JOBS.bug.plan);

// A pointer moving over the answers means someone is choosing, so the countdown holds.
asks.addEventListener("pointermove", (event) => event.pointerType === "mouse" && asks.classList.add("held"));
asks.addEventListener("pointerleave", () => asks.classList.remove("held"));

// Dragging the before and after picture holds it too, until a moment after the last move.
let dragging;
evidence.addEventListener("input", () => {
  asks.classList.add("held");
  clearTimeout(dragging);
  dragging = setTimeout(() => asks.classList.remove("held"), 3000);
});

const pause = $("pause");
pause.addEventListener("click", () => {
  const paused = stage.classList.toggle("paused");
  pause.setAttribute("aria-label", paused ? "Play the demo" : "Pause the demo");
  pause.querySelector("use").setAttribute("href", paused ? "#play-icon" : "#pause-icon");
});

new IntersectionObserver(([entry]) => {
  stage.classList.toggle("away", !entry.isIntersecting);
  if (entry.isIntersecting && run === 0) start("bug");
}, { threshold: 0.2 }).observe(stage);
