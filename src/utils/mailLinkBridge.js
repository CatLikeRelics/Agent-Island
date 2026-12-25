// This trusted asset runs inside an opaque mail frame, without access to the app.
(() => {
  const script = document.currentScript
  const channel = script.dataset.channel
  const targetOrigin = script.dataset.parentOrigin
  function activate(event) {
    const link = event.target instanceof Element ? event.target.closest('a[data-mail-url]') : null
    if (!link) return
    if (event.type === 'keydown' && event.key !== 'Enter') return
    if (event.type === 'auxclick' && event.button !== 1) return
    event.preventDefault()
    if (!event.isTrusted) return
    parent.postMessage({ type: 'agent-island:mail-link', channel, url: link.dataset.mailUrl }, targetOrigin)
  }
  document.addEventListener('click', activate, true)
  document.addEventListener('auxclick', activate, true)
  document.addEventListener('keydown', activate, true)
})()
