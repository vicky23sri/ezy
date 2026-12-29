"use client";
import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";

function read() {
  try { return JSON.parse(localStorage.getItem("tasks")) ?? []; } catch { return []; }
}

export default function App() {
  const [tasks, setTasks] = useState([]);
  const [ready, setReady] = useState(false);
  const [draft, setDraft] = useState("");
  useEffect(() => { setTasks(read()); setReady(true); }, []);
  useEffect(() => { if (ready) localStorage.setItem("tasks", JSON.stringify(tasks)); }, [tasks, ready]);

  const change = (id, patch) => setTasks(tasks.map((t) => (t.id === id ? { ...t, ...patch } : t)));
  function add(event) {
    event.preventDefault();
    if (!draft) return;
    setTasks([...tasks, { id: crypto.randomUUID(), title: draft, done: false }]);
    setDraft("");
  }

  return (
    <>
      <h1>Tasks</h1>
      <form onSubmit={add}>
        <input value={draft} onChange={(e) => setDraft(e.target.value)} aria-label="New task" />
        <button>Add</button>
      </form>
      <ul>
        <AnimatePresence>
          {tasks.map((t) => (
            <motion.li key={t.id} layout initial={{ opacity: 0, x: -20 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0 }}>
              <input type="checkbox" checked={t.done} onChange={() => change(t.id, { done: !t.done })} />
              <input value={t.title} onChange={(e) => change(t.id, { title: e.target.value })} />
              <button onClick={() => setTasks(tasks.filter((x) => x.id !== t.id))}>Remove</button>
            </motion.li>
          ))}
        </AnimatePresence>
      </ul>
      <p>{tasks.filter((t) => t.done).length} finished</p>
    </>
  );
}
