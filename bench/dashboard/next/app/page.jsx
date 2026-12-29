"use client";
import { useEffect, useState } from "react";

export default function App() {
  const [orders, setOrders] = useState(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    fetch("orders.json")
      .then((r) => { if (!r.ok) throw new Error(r.status); return r.json(); })
      .then(setOrders)
      .catch(() => setFailed(true));
  }, []);

  if (failed) return <p>Could not load orders.</p>;
  if (!orders) return <p>Loading</p>;
  const toggle = (i) => setOrders(orders.map((o, j) => (i === j ? { ...o, paid: !o.paid } : o)));
  return (
    <>
      <h1>Orders</h1>
      <p>{orders.length} orders, total {orders.reduce((s, o) => s + o.total, 0)}</p>
      <ul>
        {orders.map((o, i) => (
          <li key={o.customer}><span>{o.customer}: {o.total}</span>
            <button onClick={() => toggle(i)}>{o.paid ? "Paid" : "Unpaid"}</button></li>
        ))}
      </ul>
    </>
  );
}
