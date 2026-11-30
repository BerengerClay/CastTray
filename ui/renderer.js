const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const ICONS = window.ICONS;

const deviceTabsEl = document.getElementById('deviceTabs');
const contentEl = document.getElementById('content');
const rescanBtn = document.getElementById('rescanBtn');

let devices = [];
let selectedId = null;
let userManuallySelected = false;
let isSeeking = false;
let isAdjustingVol = false;

function formatTime(sec) {
  if (!sec || sec < 0 || !Number.isFinite(sec)) return '0:00';
  const s = Math.floor(sec);
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, '0')}`;
}

function getSelectedDevice() {
  if (!devices.length) return null;
  if (userManuallySelected) {
    const found = devices.find((d) => d.id === selectedId);
    if (found) return found;
  }
  selectedId = devices[0].id;
  return devices[0];
}

function escapeHtml(str) {
  return String(str || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function getLivePosition(media) {
  if (!media) return 0;
  let pos = media.currentTime || 0;
  if (media.playerState === 'PLAYING' && media.updatedAt) {
    pos += (Date.now() - media.updatedAt) / 1000;
  }
  if (media.duration && pos > media.duration) pos = media.duration;
  return Math.max(0, pos);
}

function renderTabs() {
  if (!devices.length) {
    deviceTabsEl.innerHTML = '<span class="tabs-empty">Aucun appareil</span>';
    return;
  }
  const active = getSelectedDevice();
  deviceTabsEl.innerHTML = devices
    .map((d) => {
      const dotClass = !d.isIdle ? 'playing' : d.connected ? 'connected' : '';
      const activeClass = active && active.id === d.id ? 'active' : '';
      return `
        <button class="device-tab ${activeClass}" data-id="${escapeHtml(d.id)}">
          <span class="dot ${dotClass}"></span>
          <span>${escapeHtml(d.friendlyName)}</span>
        </button>
      `;
    })
    .join('');

  deviceTabsEl.querySelectorAll('.device-tab').forEach((btn) => {
    btn.addEventListener('click', () => {
      selectedId = btn.dataset.id;
      userManuallySelected = true;
      render();
    });
  });
}

function render() {
  renderTabs();
  const d = getSelectedDevice();

  if (!d) {
    contentEl.innerHTML = `
      <div class="empty-state">
        ${ICONS.cast(32)}
        <p>Aucune enceinte Google Cast détectée sur ce Wi-Fi.<br>Vérifie qu'elles sont allumées et clique sur ↻.</p>
      </div>
    `;
    return;
  }

  const media = d.media;
  const isPlaying = media && media.playerState === 'PLAYING';
  const hasMedia = Boolean(media);
  const pos = getLivePosition(media);
  const dur = media && media.duration ? media.duration : 0;
  const volPct = Math.round((d.volume || 0) * 100);

  const artworkHtml =
    media && media.artworkUrl
      ? `<img class="artwork" src="${escapeHtml(media.artworkUrl)}" alt="" />`
      : `<div class="artwork">${ICONS.music}</div>`;

  const sourceLabel = d.isIdle
    ? `${d.modelName || 'Google Cast'} • En veille`
    : `Diffusion : ${d.appName || 'Cast'}`;

  const titleText = hasMedia
    ? media.title
    : d.isIdle
    ? 'Aucune lecture en cours'
    : d.statusText || d.appName || 'Connecté';

  const subtitleText = hasMedia
    ? media.subtitle || media.albumName || ''
    : d.connected
    ? 'Prêt — contrôle du volume disponible'
    : 'Connexion en cours...';

  contentEl.innerHTML = `
    <div class="media-row">
      ${artworkHtml}
      <div class="media-info">
        <div class="app-source">${escapeHtml(sourceLabel)}</div>
        <div class="title" title="${escapeHtml(titleText)}">${escapeHtml(titleText)}</div>
        <div class="subtitle" title="${escapeHtml(subtitleText)}">${escapeHtml(subtitleText)}</div>
      </div>
      <button class="play-btn" id="playPauseBtn" ${!hasMedia ? 'disabled' : ''} title="${isPlaying ? 'Pause' : 'Lecture'}">
        ${isPlaying ? ICONS.pause : ICONS.play}
      </button>
    </div>

    <div class="transport-row">
      <button class="icon-btn" id="prevBtn" ${!hasMedia ? 'disabled' : ''} title="Précédent">
        ${ICONS.prev}
      </button>
      <button class="icon-btn" id="back10Btn" ${!hasMedia || !dur ? 'disabled' : ''} title="-10 s">
        ${ICONS.back10}
      </button>
      <div class="progress-wrap">
        <input class="slider" id="seekSlider" type="range" min="0" max="${dur || 100}" value="${dur ? Math.round(pos) : 0}" style="--pct: ${dur ? Math.min(100, (pos / dur) * 100).toFixed(1) : 0}%" ${!hasMedia || !dur ? 'disabled' : ''} />
        <div class="time-row">
          <span id="timeElapsed">${formatTime(pos)}</span>
          <span>${dur ? formatTime(dur) : '--:--'}</span>
        </div>
      </div>
      <button class="icon-btn" id="fwd10Btn" ${!hasMedia || !dur ? 'disabled' : ''} title="+10 s">
        ${ICONS.fwd10}
      </button>
      <button class="icon-btn" id="nextBtn" ${!hasMedia ? 'disabled' : ''} title="Suivant">
        ${ICONS.next}
      </button>
    </div>

    <div class="volume-row">
      <button class="icon-btn" id="muteBtn" ${!d.connected ? 'disabled' : ''} title="${d.muted ? 'Réactiver le son' : 'Couper le son'}">
        ${d.muted || volPct === 0 ? ICONS.volumeMuted : ICONS.volume}
      </button>
      <input class="slider" id="volSlider" type="range" min="0" max="100" value="${volPct}" style="--pct: ${volPct}%" ${!d.connected ? 'disabled' : ''} />
      <span class="vol-pct" id="volPct">${volPct}%</span>
    </div>

    <div class="cast-pill">
      <div class="cast-device-name">
        ${ICONS.cast(18)}
        <span>${escapeHtml(d.friendlyName)}</span>
      </div>
      ${
        !d.isIdle
          ? `<button class="stop-btn" id="stopCastBtn">
              ${ICONS.stop}
              Arrêter la diffusion
            </button>`
          : `<span class="status-label">${d.connected ? 'Connecté' : 'Hors ligne'}</span>`
      }
    </div>
  `;

  bindControls(d, isPlaying, pos);
}

function bindControls(d, isPlaying, pos) {
  const playPauseBtn = document.getElementById('playPauseBtn');
  if (playPauseBtn) {
    playPauseBtn.addEventListener('click', () => {
      invoke(isPlaying ? 'cast_pause' : 'cast_play', { id: d.id });
    });
  }

  const prevBtn = document.getElementById('prevBtn');
  if (prevBtn) prevBtn.addEventListener('click', () => invoke('cast_previous', { id: d.id }));

  const nextBtn = document.getElementById('nextBtn');
  if (nextBtn) nextBtn.addEventListener('click', () => invoke('cast_next', { id: d.id }));

  const back10Btn = document.getElementById('back10Btn');
  if (back10Btn) {
    back10Btn.addEventListener('click', () =>
      invoke('cast_seek', { id: d.id, time: Math.max(0, pos - 10) })
    );
  }

  const fwd10Btn = document.getElementById('fwd10Btn');
  if (fwd10Btn) {
    fwd10Btn.addEventListener('click', () =>
      invoke('cast_seek', { id: d.id, time: pos + 10 })
    );
  }

  const seekSlider = document.getElementById('seekSlider');
  if (seekSlider) {
    seekSlider.addEventListener('mousedown', () => { isSeeking = true; });
    seekSlider.addEventListener('input', () => {
      const max = Number(seekSlider.max) || 100;
      seekSlider.style.setProperty('--pct', `${Math.min(100, (Number(seekSlider.value) / max) * 100).toFixed(1)}%`);
      const timeEl = document.getElementById('timeElapsed');
      if (timeEl) timeEl.textContent = formatTime(Number(seekSlider.value));
    });
    seekSlider.addEventListener('change', () => {
      isSeeking = false;
      invoke('cast_seek', { id: d.id, time: Number(seekSlider.value) });
    });
  }

  const muteBtn = document.getElementById('muteBtn');
  if (muteBtn) {
    muteBtn.addEventListener('click', () =>
      invoke('cast_set_muted', { id: d.id, muted: !d.muted })
    );
  }

  const volSlider = document.getElementById('volSlider');
  const volPctEl = document.getElementById('volPct');
  if (volSlider) {
    let lastVolSentAt = 0;
    let volTimer = null;
    const sendVol = (val) => {
      invoke('cast_set_volume', { id: d.id, level: Number(val) / 100 });
    };

    volSlider.addEventListener('pointerdown', () => { isAdjustingVol = true; });
    volSlider.addEventListener('input', () => {
      volSlider.style.setProperty('--pct', `${volSlider.value}%`);
      if (volPctEl) volPctEl.textContent = `${volSlider.value}%`;
      const now = Date.now();
      if (now - lastVolSentAt >= 80) {
        lastVolSentAt = now;
        if (volTimer) { clearTimeout(volTimer); volTimer = null; }
        sendVol(volSlider.value);
      } else {
        clearTimeout(volTimer);
        volTimer = setTimeout(() => {
          lastVolSentAt = Date.now();
          volTimer = null;
          sendVol(volSlider.value);
        }, 80);
      }
    });
    volSlider.addEventListener('change', () => {
      isAdjustingVol = false;
      if (volTimer) { clearTimeout(volTimer); volTimer = null; }
      sendVol(volSlider.value);
    });
  }

  const stopCastBtn = document.getElementById('stopCastBtn');
  if (stopCastBtn) {
    stopCastBtn.addEventListener('click', () => invoke('cast_stop', { id: d.id }));
  }
}

rescanBtn.addEventListener('click', () => {
  invoke('cast_rescan');
});

window.addEventListener('pointerup', () => {
  isSeeking = false;
  isAdjustingVol = false;
});

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    invoke('hide_window');
  }
});

async function refreshDevices() {
  try {
    const next = await invoke('cast_get_devices');
    devices = next || [];
    if (!isSeeking && !isAdjustingVol) {
      render();
    }
  } catch {}
}

window.addEventListener('focus', () => {
  refreshDevices();
});

if (typeof listen === 'function') {
  listen('cast:devices-updated', (event) => {
    devices = event.payload || [];
    if (!isSeeking && !isAdjustingVol) {
      render();
    }
  }).catch(() => {});
}

setInterval(() => {
  if (isSeeking) return;
  const d = getSelectedDevice();
  if (!d || !d.media || d.media.playerState !== 'PLAYING') return;
  const pos = getLivePosition(d.media);
  const timeEl = document.getElementById('timeElapsed');
  const seekSlider = document.getElementById('seekSlider');
  if (timeEl) timeEl.textContent = formatTime(pos);
  if (seekSlider && d.media.duration) {
    seekSlider.value = Math.round(pos);
    seekSlider.style.setProperty('--pct', `${Math.min(100, (pos / d.media.duration) * 100).toFixed(1)}%`);
  }
}, 1000);

refreshDevices();
