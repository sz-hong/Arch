import { useState } from "react"
import { menu } from "./menu"
import { Drink } from "./Drink"

export default function App() {
  const [bag, showBag] = useState(false)
  const [order, update] = useState<number[]>([])
  const total = order.reduce((sum, i) => sum + menu[i].price, 0)
  return <main>
    <header>
      <b>mori.</b>
      <nav>
        <button data-action="menu" onClick={() => showBag(false)}>飲品</button>
        <button data-action="bag" onClick={() => showBag(true)}>購物袋 · {order.length}</button>
      </nav>
    </header>
    <small>MORI COFFEE　 /　 TAKEAWAY</small>
    {bag ? <section>
      <h1>我的購物袋</h1>
      {order.length === 0 && <p>還沒有選擇飲品</p>}
      {order.map((i,k) => <p key={k} className="line">
        {menu[i].name}<strong>NT$ {menu[i].price}</strong>
      </p>)}
      <footer className="line">
        <button data-action="clear" disabled={!order.length} onClick={() => update([])}>清空購物袋</button>
        <strong>合計　NT$ {total}</strong>
      </footer>
    </section> : <section>
      <h1>今日特選</h1>
      <div className="grid">
        {menu.map((item,i) => <Drink key={item.id} item={item} add={() => update([...order,i])} />)}
      </div>
      <footer className="line"><span>門市自取 · 約 10 分鐘</span><strong>小計　NT$ {total}</strong></footer>
    </section>}
  </main>
}
