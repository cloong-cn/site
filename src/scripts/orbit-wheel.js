/* Desktop gestures move the outline itself. The compact button opens
   a temporary picker so the article stays visible under the thumb. */
(function () {
  'use strict';

  var Site = window.Site = window.Site || {};
  Site.orbitWheel = function (rail, toggle, links, actions) {
    var view = rail.querySelector('.orbit-window');
    var reduce = matchMedia('(prefers-reduced-motion: reduce)');
    var end = links.length - 1;
    var veil, picker, labels;
    /* Copy the curve before the mobile dialog straightens its own paths. */
    var arc = rail.querySelector('.orbit-line').cloneNode(true);
    function makePicker() {
      veil = document.createElement('div');
      veil.className = 'orbit-veil';
      picker = document.createElement('div');
      picker.className = 'orbit-wheel';
      picker.setAttribute('aria-hidden', 'true');
      picker.appendChild(arc);
      picker.appendChild(rail.querySelector('.orbit-dot').cloneNode(true));
      labels = links.map(function (link, i) {
        var label = document.createElement('span');
        label.className = link.dataset.level === '3' ? 'wheel-label orbit-sub' : 'wheel-label';
        label.textContent = i ? link.textContent : '文章开头';
        label.hidden = true;
        picker.appendChild(label);
        return label;
      });
    }

    var drag, suppress, frame, idle, dismiss, previous;
    var height, position, target, selected, initial, settling, compact;
    var filtered, offset, dismissAt;
    var first = 0, after = 0, turning = false;
    function active() { return turning; }
    function clamp(n) { return Math.max(0, Math.min(end, n)); }

    /* Project the labels onto the original arc. Compress and fade distant
       titles as they rotate away, leaving the marker fixed at the centre. */
    function paint() {
      if (!compact) return actions.paint(position + offset, selected);
      var radius = height / 2;
      var angle = Math.min(.54, actions.step / radius);
      var range = 1 / angle;
      var start = Math.max(0, Math.ceil(position - range));
      var stop = Math.min(labels.length, Math.floor(position + range) + 1);
      for (var j = first; j < after; j++) {
        if (j < start || j >= stop) labels[j].hidden = true;
      }
      first = start;
      after = stop;
      for (var i = start; i < stop; i++) {
        var label = labels[i];
        if (label.hidden) label.hidden = false;
        var a = (i - position) * angle;
        var y = Math.sin(a), scale = Math.cos(a);
        /* Both layouts place the resting tick at the vertex. Moving the
           whole label keeps its width and line breaks stable while spinning. */
        label.style.transform = 'translate(' + (55 * y * y) + 'px,' + (radius * y) + 'px) scaleY(' + scale + ')';
        var fade = Math.min(1, (1 - Math.abs(a)) * 4);
        label.style.opacity = i === selected ? 1 : .96 * Math.pow(scale, 1.6) * fade;
        label.classList.toggle('is-centered', i === selected);
      }
    }
    function tick(now) {
      frame = 0;
      var dt = Math.max(1, Math.min(48, now - previous));
      previous = now;
      /* Critically damped motion starts gently and retargets without queuing
         scrolls. Integrate both stages with the same frame interval. */
      var t = dt / (drag ? 40 : 50), decay = Math.exp(-t);
      position = target + (position - target + (filtered - target) * t) * decay;
      filtered = target + (filtered - target) * decay;
      offset *= decay;
      var done = reduce.matches || (Math.abs(position - target) < .0005 &&
        Math.abs(filtered - target) < .0005 && Math.abs(offset) < .0005);
      if (done) {
        position = filtered = target;
        offset = 0;
      }
      if (Math.abs(position - selected) >= .55 || (settling && done)) selected = clamp(Math.round(position));
      if (reduce.matches) position = filtered = selected;
      actions.preview(clamp(position), selected);
      paint();
      if (!done) frame = requestAnimationFrame(tick);
      else if (settling) {
        if (selected !== initial) actions.commit(selected);
        if (compact && now < dismissAt) dismiss = setTimeout(reset, dismissAt - now);
        else reset();
      }
    }
    function animate() {
      if (frame) return;
      previous = performance.now() - 8;
      frame = requestAnimationFrame(tick);
    }
    function begin() {
      if (dismiss) reset();
      if (picker) {
        picker.classList.remove('is-settling');
        veil.classList.remove('is-settling');
      }
      if (!active()) {
        turning = true;
        initial = selected = actions.current();
        position = filtered = target = selected;
        compact = !!toggle.offsetWidth;
        var marker = actions.start();
        offset = compact ? 0 : marker - selected;
        if (compact) {
          if (!picker) makePicker();
          toggle.classList.add('is-turning');
          toggle.after(veil, picker);
          height = picker.clientHeight;
        } else {
          rail.classList.add('is-turning');
        }
        paint();
      }
      settling = false;
    }
    function turn(value) {
      var limit = clamp(value), excess = value - limit;
      target = limit + .32 * Math.tanh(excess);
      animate();
    }
    function reset() {
      drag = null;
      if (!active()) return;
      clearTimeout(idle);
      clearTimeout(dismiss);
      dismiss = 0;
      cancelAnimationFrame(frame);
      frame = 0;
      turning = false;
      if (compact) {
        picker.remove();
        veil.remove();
        toggle.classList.remove('is-turning');
      } else {
        rail.classList.remove('is-turning');
      }
      actions.restore();
    }
    function snap() {
      clearTimeout(idle);
      settling = true;
      if (compact) {
        picker.classList.add('is-settling');
        veil.classList.add('is-settling');
      }
      target = clamp(Math.round(target));
      dismissAt = performance.now() + (reduce.matches ? 100 : 340);
      animate();
    }

    function down(e) {
      if (!e.isPrimary || e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
      if (e.currentTarget === view && rail.classList.contains('is-list')) return;
      e.target.setPointerCapture(e.pointerId);
      suppress = false;
      if (active()) reset();
      drag = { id: e.pointerId, start: e.clientY, moving: false };
    }
    function move(e) {
      if (!drag || drag.id !== e.pointerId) return;
      var dy = drag.start - e.clientY;
      if (!drag.moving) {
        if (Math.abs(dy) < 6) return;
        drag.moving = suppress = true;
        begin();
        drag.from = selected;
      }
      turn(drag.from + dy / actions.step);
    }
    function up(e) {
      if (!drag || drag.id !== e.pointerId) return;
      if (drag.moving) {
        if (e.type === 'pointerup') snap();
        else reset();
      }
      drag = null;
    }
    function wheel(e) {
      if (drag || e.ctrlKey || e.metaKey || !e.cancelable || Math.abs(e.deltaX) >= Math.abs(e.deltaY)) return;
      if (e.currentTarget === view && rail.classList.contains('is-list')) return;
      e.preventDefault();
      begin();
      var units = e.deltaMode === 1 ? 3 : e.deltaMode === 2 ? 1 : 100;
      turn(target + Math.max(-1, Math.min(1, e.deltaY / units)));
      clearTimeout(idle);
      idle = setTimeout(snap, 150);
    }
    [toggle, view].forEach(function (zone) {
      zone.addEventListener('pointerdown', down);
      zone.addEventListener('pointermove', move);
      zone.addEventListener('pointerup', up);
      zone.addEventListener('pointercancel', up);
      zone.addEventListener('lostpointercapture', up);
      zone.addEventListener('wheel', wheel, { passive: false });
      zone.addEventListener('dragstart', function (e) { e.preventDefault(); });
      zone.addEventListener('click', function (e) {
        if (!suppress || !e.detail || rail.classList.contains('is-list') && zone === view) return;
        suppress = false;
        e.preventDefault();
        e.stopImmediatePropagation();
      }, true);
    });
    /* Give control back immediately when scrolling or clicking outside the dial. */
    window.addEventListener('wheel', function (e) {
      if (active() && !e.defaultPrevented) reset();
    }, { passive: true });
    window.addEventListener('pointerdown', function (e) {
      if (active() && !toggle.contains(e.target) && !view.contains(e.target)) reset();
    }, true);
    window.addEventListener('keydown', function (e) {
      if (active() && /^(ArrowUp|ArrowDown|PageUp|PageDown|Home|End|Escape| |Enter)$/.test(e.key)) reset();
    });
    window.addEventListener('blur', reset);
    return { active: active, reset: reset };
  };
})();
