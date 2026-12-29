// Your own JavaScript. Framly hands each `use:name` element to the function with that name.
import gsap from "https://cdn.jsdelivr.net/npm/gsap@3.13.0/+esm";

// GSAP: the box floats up and down until it leaves the page.
export function float(element) {
  const moving = gsap.to(element, { y: -24, rotation: 6, duration: 1.2, yoyo: true, repeat: -1, ease: "sine.inOut" });
  return () => moving.kill(); // called when the element is removed
}

// Counts smoothly to the value, each time it changes.
export function countTo(element, start) {
  const shown = { n: 0 };
  const go = (value) =>
    gsap.to(shown, { n: value, duration: 0.8, onUpdate: () => (element.textContent = Math.round(shown.n)) });
  go(start);
  return { update: go };
}
