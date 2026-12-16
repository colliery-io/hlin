// A module that calls the shell's proxy itself when its parent asks, and
// reports what happened. Plain JavaScript under the same frame and CSP as any
// module, as the sample platform's hostile module is.
window.addEventListener('message', async (event) => {
  if (event.source !== window.parent) return;
  const ask = JSON.parse(event.data);
  if (ask.type !== 'call') return;
  const answer = { type: 'result', id: ask.id };
  try {
    const response = await fetch(ask.url, {
      method: ask.method || 'GET',
      headers: ask.key ? { authorization: `Bearer ${ask.key}` } : {},
      // As the SDK would: no credentials. `include` is a test of what the
      // browser then does with the session cookie.
      credentials: ask.credentials || 'omit',
      body: ask.method === 'POST' ? '{}' : undefined,
    });
    answer.status = response.status;
    answer.body = await response.json();
  } catch (error) {
    answer.error = String(error);
  }
  window.parent.postMessage(JSON.stringify(answer), '*');
});
window.parent.postMessage(JSON.stringify({ type: 'ready' }), '*');
