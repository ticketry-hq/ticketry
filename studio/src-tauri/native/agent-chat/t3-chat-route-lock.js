// ticketry: T3 chat route lock, run at document start after t3-chat-init.t3-0.1.14.js.
// view_builder.rs replaces __ENV__ with the JSON-escaped environment id.
//
// on_navigation does not see in-app route changes (plan, Phase 0 step 13), so the page
// itself holds the thread route: it records the thread path at document start, hides the
// document in the same tick as any drift (pushState, replaceState, popstate), and snaps
// back with the native replaceState plus a popstate the router listens to. It cannot
// report to Ticketry (its IPC is refused); Ticketry's route guard polls
// window.__ticketryRoute and decides what the tab shows.
//
// Evidence: .scratch/t3-chat-host/phase-1/evidence/routelock.json (t3@0.1.14 in Chrome):
// external pushState and router clicks snap back unpainted; an archive-style bounce gives
// up hidden; a reload on a drifted page stays hidden.
(function ticketryRouteLock() {
  var ENV = __ENV__;
  var threadPath = new RegExp("^/" + ENV.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "/[^/]+$");
  var locked = location.pathname;
  var state = { lockRunning: true, locked: locked, hidden: false, gaveUp: null, snaps: 0 };
  window.__ticketryRoute = state;
  var setHidden = function (hidden) {
    state.hidden = hidden;
    var apply = function () {
      var root = document.documentElement;
      if (hidden) root.style.setProperty("visibility", "hidden", "important");
      else root.style.removeProperty("visibility");
    };
    if (document.documentElement) apply();
    else document.addEventListener("readystatechange", apply, { once: true });
  };
  if (!threadPath.test(locked)) {
    // Not a thread page (/pair, a reload after drift, /draft/...): never paint it.
    state.locked = null;
    if (locked === "/pair") state.gaveUp = "pair";
    setHidden(true);
    return;
  }
  var H = window.history;
  var push = H.pushState;
  var replace = H.replaceState;
  var drifts = [];
  var bounces = 0;
  var lastSnapAt = 0;
  var pending = false;
  function onChange() {
    var path = location.pathname;
    if (path === locked) {
      if (state.hidden && !state.gaveUp) setHidden(false);
      return;
    }
    setHidden(true);
    if (state.gaveUp) return;
    if (path === "/pair") {
      state.gaveUp = "pair";
      return;
    }
    var now = Date.now();
    // A bounce is a drift soon after a snap: the page keeps leaving (an archive does this).
    if (lastSnapAt && now - lastSnapAt < 1500) bounces++;
    drifts = drifts.filter(function (t) { return now - t < 10000; });
    drifts.push(now);
    if (bounces >= 2) {
      state.gaveUp = "bounced";
      return;
    }
    if (drifts.length > 5) {
      state.gaveUp = "wandered";
      return;
    }
    if (pending) return;
    pending = true;
    setTimeout(function () {
      pending = false;
      if (location.pathname === locked) return onChange();
      state.snaps++;
      lastSnapAt = Date.now();
      replace.call(H, H.state, "", locked);
      window.dispatchEvent(new PopStateEvent("popstate", { state: H.state }));
    }, 0);
  }
  H.pushState = function () {
    var result = push.apply(H, arguments);
    onChange();
    return result;
  };
  H.replaceState = function () {
    var result = replace.apply(H, arguments);
    onChange();
    return result;
  };
  window.addEventListener("popstate", onChange, true);
})();
