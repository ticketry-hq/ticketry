// ticketry: keeps the reading position of a T3 chat across a reload of its page. Run at
// document start after t3-chat-route-lock.js, pinned to t3@0.1.14 like the init script.
// view_builder.rs replaces __LAUNCH__ with an id of this Ticketry launch.
//
// Ticketry closes the page of a chat nobody has looked at for a while and loads it again
// on return (unused_view_sweep.rs). T3 remembers where a thread was scrolled to only in
// the page's memory, so a loaded page opens at the end. This script saves the position in
// the chat views' own data store while the person reads and goes back to it on load.
//
// Only a position away from the end is saved: at the end T3 follows new messages by
// itself. A position is used within the launch that saved it, so a fresh start opens at
// the end as before.
//
// T3 0.1.14 selectors: the scroller is .messages-timeline-scroll, a virtualized list, so
// only rows near the viewport exist. Rows carry data-timeline-row-id. The labelled button
// outside every row is "Load earlier turns"; a page starts with the latest turns only.
// While a page opens T3 scrolls to the end, and stops when it sees a wheel turn upwards.
(function ticketryReadingPosition() {
  var LAUNCH = __LAUNCH__;
  var route = window.__ticketryRoute;
  if (!route || !route.locked) return;
  var PREFIX = "ticketry.chat.readingPosition:";
  var KEY = PREFIX + route.locked;
  var SCROLLER = ".messages-timeline-scroll";
  var ROW = "[data-timeline-row-id]";
  var AT_END = 2;
  var SAVE_DELAY = 150;
  var STEP = 40;
  // The position must hold this many steps: rows change height while a page opens.
  var SETTLED_STEPS = 8;
  var LOAD_LIMIT = 20000;
  var SEARCH_LIMIT = 6000;
  // A place found within this time appears without the jump from the end.
  var CONCEAL_LIMIT = 1000;

  var storage = null;
  try { storage = window.localStorage; } catch (error) { return; }
  var earlierLoads = 0;
  var restoring = null;
  var saveTimer = null;

  function scroller() { return document.querySelector(SCROLLER); }
  function rowsOf(list) { return Array.prototype.slice.call(list.querySelectorAll(ROW)); }
  function topIn(list, row) {
    return row.getBoundingClientRect().top - list.getBoundingClientRect().top;
  }
  function belowView(list) { return list.scrollHeight - list.clientHeight - list.scrollTop; }

  function save() {
    saveTimer = null;
    var list = scroller();
    if (restoring || !list) return;
    var rows = rowsOf(list);
    if (!rows.length) return;
    try {
      if (belowView(list) <= AT_END) return storage.removeItem(KEY);
      // Every rendered row on screen, topmost first: a row can be replaced (a running
      // turn's work folds when it ends), and then the next one still marks the place.
      var anchors = rows
        .map(function (row) {
          var top = topIn(list, row);
          return { id: row.dataset.timelineRowId, top: top, bottom: top + row.offsetHeight };
        })
        .filter(function (row) { return row.bottom > 0 && row.top < list.clientHeight; })
        .sort(function (a, b) { return a.top - b.top; })
        .map(function (row) { return [row.id, Math.round(row.top)]; });
      if (!anchors.length) return;
      storage.setItem(KEY, JSON.stringify({
        launch: LAUNCH,
        anchors: anchors,
        below: Math.round(belowView(list)),
        earlierLoads: earlierLoads,
      }));
    } catch (error) { /* A full store costs the position, never the chat. */ }
  }

  document.addEventListener("scroll", function (event) {
    if (restoring || !event.target.matches || !event.target.matches(SCROLLER)) return;
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(save, SAVE_DELAY);
  }, { capture: true, passive: true });

  function earlierButton(list) {
    return Array.prototype.slice.call(list.querySelectorAll("button[aria-label]"))
      .filter(function (button) { return !button.closest(ROW); })[0] || null;
  }
  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("button[aria-label]");
    var list = button && button.closest(SCROLLER);
    if (list && button === earlierButton(list)) earlierLoads += 1;
  }, { capture: true });

  // Moves the list as the person's own scrolling does, so T3 stops following the end.
  function moveTo(list, top) {
    list.dispatchEvent(new WheelEvent("wheel", { deltaY: -1, bubbles: true }));
    list.scrollTop = Math.max(0, top);
  }

  function read(key) {
    try {
      var saved = JSON.parse(storage.getItem(key) || "null");
      return saved && saved.launch === LAUNCH && Array.isArray(saved.anchors) ? saved : null;
    } catch (error) { return null; }
  }
  /** This thread's position; those of earlier launches are dropped. */
  function savedPosition() {
    try {
      Object.keys(storage)
        .filter(function (key) { return key.indexOf(PREFIX) === 0 && !read(key); })
        .forEach(function (key) { storage.removeItem(key); });
    } catch (error) { /* Left for the next load. */ }
    return read(KEY);
  }

  // The scroll that brings a saved row back to its place, or null while none is rendered.
  function correction(list, anchors) {
    var rows = rowsOf(list);
    for (var i = 0; i < anchors.length; i++) {
      for (var j = 0; j < rows.length; j++) {
        if (rows[j].dataset.timelineRowId === anchors[i][0]) {
          return topIn(list, rows[j]) - anchors[i][1];
        }
      }
    }
    return null;
  }

  function restore(saved) {
    var opened = Date.now();
    var searching = null;
    var settled = 0;
    var loads = 0;
    var guessed = false;
    var waitingFor = null;
    var concealed = null;
    restoring = { stop: false };
    var session = restoring;
    // The person's own scroll or key wins at once.
    var takeOver = function (event) {
      if (!event.isTrusted) return;
      session.stop = true;
      finish();
    };
    var takeOvers = ["wheel", "touchmove", "pointerdown", "keydown"];
    takeOvers.forEach(function (type) {
      window.addEventListener(type, takeOver, { capture: true, passive: true });
    });
    function reveal() {
      if (concealed) concealed.style.removeProperty("visibility");
      concealed = null;
    }
    function finish() {
      reveal();
      restoring = null;
      takeOvers.forEach(function (type) {
        window.removeEventListener(type, takeOver, { capture: true });
      });
    }

    function step() {
      if (session.stop) return;
      var list = scroller();
      var now = Date.now();
      if (!list || !list.querySelector(ROW)) {
        return now - opened > LOAD_LIMIT ? finish() : setTimeout(step, STEP);
      }
      if (searching === null) {
        searching = now;
        concealed = list;
        list.style.setProperty("visibility", "hidden");
      }
      if (now - searching > CONCEAL_LIMIT) reveal();
      if (now - searching > SEARCH_LIMIT) {
        if (settled === 0) list.scrollTop = list.scrollHeight;
        return finish();
      }
      var offBy = correction(list, saved.anchors);
      if (offBy !== null) {
        if (Math.abs(offBy) > 1) {
          settled = 0;
          moveTo(list, list.scrollTop + offBy);
        } else {
          reveal();
          if (++settled >= SETTLED_STEPS) return finish();
        }
      } else {
        settled = 0;
        search(list);
      }
      setTimeout(step, STEP);
    }

    // Starts near the saved distance from the end, then walks up a screen at a time,
    // loading as many earlier turns as the person had.
    function search(list) {
      if (waitingFor !== null) {
        if (list.scrollHeight === waitingFor) return;
        waitingFor = null;
      }
      if (!guessed) {
        guessed = true;
        moveTo(list, list.scrollHeight - list.clientHeight - Math.max(0, saved.below - list.clientHeight));
      } else if (list.scrollTop > 0) {
        moveTo(list, list.scrollTop - list.clientHeight * 0.8);
      } else if (loads < (saved.earlierLoads || 0) && earlierButton(list)) {
        loads += 1;
        waitingFor = list.scrollHeight;
        earlierButton(list).click();
      } else {
        // Rows were measured on the way up, so the next walk from the end misses none.
        moveTo(list, list.scrollHeight);
      }
    }
    step();
  }

  var saved = savedPosition();
  if (saved) restore(saved);
})();
