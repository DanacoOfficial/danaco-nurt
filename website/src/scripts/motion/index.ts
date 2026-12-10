// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/scripts/motion/index.ts
// Responsibility:   Starts the motion layer of the site when the document is marked for motion: entrances, counters, tilting cards, the terminal session and, on pages that have it, the three-dimensional mark, whose WebGL code is loaded only there, after the page has loaded and the browser is idle, and only on a device with a fine pointer, at least four processor cores and no request to save data; elsewhere the flat mark stays. A reader who asks for reduced motion receives none of it.
// Dependencies:     website.src.scripts.motion.reveal, website.src.scripts.motion.counter, website.src.scripts.motion.tilt, website.src.scripts.motion.session, website.src.scripts.motion.mark-scene
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { startCounters } from './counter';
import { startReveal } from './reveal';
import { startSessions } from './session';
import { startTilt } from './tilt';

interface DataSaving {
  connection?: { saveData?: boolean };
}

/** Whether the device can draw the WebGL mark without delaying the first interaction with the page. */
function markSceneAllowed(): boolean {
  if ((navigator as Navigator & DataSaving).connection?.saveData) {
    return false;
  }
  if (!window.matchMedia('(pointer: fine)').matches) {
    return false;
  }
  return (navigator.hardwareConcurrency ?? 4) >= 4;
}

/** Runs the task after the load event, when the browser reports idle time. */
function whenIdle(task: () => void): void {
  // Schedules the task for the idle time of the browser.
  const schedule = (): void => {
    if ('requestIdleCallback' in window) {
      window.requestIdleCallback(task, { timeout: 4000 });
    } else {
      setTimeout(task, 1500);
    }
  };
  if (document.readyState === 'complete') {
    schedule();
  } else {
    window.addEventListener('load', schedule, { once: true });
  }
}

// Starts the motion of the page.
export function startMotion(): void {
  const root = document.documentElement;
  if (!root.classList.contains('motion')) {
    return;
  }
  root.setAttribute('data-motion-ready', '');
  startReveal();
  startCounters();
  startTilt();
  startSessions();
  if (document.querySelector('[data-mark-scene]') && markSceneAllowed()) {
    whenIdle(() => {
      import('./mark-scene')
        .then((module) => module.startMarkScene())
        .catch(() => undefined);
    });
  }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
