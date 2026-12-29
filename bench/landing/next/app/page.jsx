"use client";
import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";

export default function App() {
  const [open, setOpen] = useState(true);
  return (
    <>
      <motion.h1 initial={{ opacity: 0, y: 30 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.6 }}>Ship faster</motion.h1>
      <div className="cards">
        {["Fast", "Small", "Simple"].map((name, i) => (
          <motion.div key={name} className="card" initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: i * 0.1 }}>{name}</motion.div>
        ))}
      </div>
      <button onClick={() => setOpen(!open)}>Details</button>
      <AnimatePresence>
        {open && <motion.p initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.3 }}>Here are the details.</motion.p>}
      </AnimatePresence>
    </>
  );
}
