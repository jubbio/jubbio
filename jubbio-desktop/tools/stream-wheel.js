(() => {
  const topic = 'jubbio-feed-wheel';
  if (window === window.top) {
    if (!new URLSearchParams(location.search).get('u')?.startsWith('jubbio-stream:')) return;
    const forward = data => {
      if (document.fullscreenElement || !Number.isFinite(data.dy)) return;
      window.ipc?.postMessage(JSON.stringify({ type: topic, dy: Math.max(-10000, Math.min(10000, data.dy)) }));
    };
    window.addEventListener('message', event => {
      if (event.data?.type !== topic) return;
      try {
        const host = new URL(event.origin).hostname;
        if (!['player.twitch.tv', 'www.twitch.tv', 'player.kick.com', 'kick.com', 'www.youtube.com', 'www.youtube-nocookie.com'].includes(host)) return;
      } catch { return; }
      forward(event.data);
    });
    window.addEventListener('wheel', event => {
      if (event.ctrlKey || document.fullscreenElement || !event.isTrusted) return;
      const factor = event.deltaMode === 1 ? 20 : event.deltaMode === 2 ? innerHeight : 1;
      forward({ dy: event.deltaY * factor });
      event.preventDefault();
      event.stopImmediatePropagation();
    }, { capture: true, passive: false });
  } else {
    window.addEventListener('wheel', event => {
      if (event.ctrlKey || document.fullscreenElement || !event.isTrusted) return;
      const factor = event.deltaMode === 1 ? 20 : event.deltaMode === 2 ? innerHeight : 1;
      // `*` because the player's origin differs per platform (`https://embed.localhost` on
      // WebView2, `embed://localhost` elsewhere); the listener validates the sender host.
      window.top.postMessage({ type: topic, dy: event.deltaY * factor }, '*');
      event.preventDefault();
      event.stopImmediatePropagation();
    }, { capture: true, passive: false });
  }
})();
