export function keyboardScroll(node: HTMLElement) {
  const update = () => {
    if (node.scrollWidth > node.clientWidth) {
      node.tabIndex = 0;
    } else {
      node.removeAttribute('tabindex');
    }
  };
  const observer = new ResizeObserver(update);
  observer.observe(node);
  update();

  return { destroy: () => observer.disconnect() };
}
