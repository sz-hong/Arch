import { clsx } from "clsx"

type Item = { id: string, name: string, note: string, price: number }

export function Drink({ item, add }: { item: Item, add: () => void }) {
  return <article>
    <div className={clsx("photo",item.id)}>
      <div className="cup"><i>m.</i></div>
    </div>
    <div className="detail">
      <small>{item.note}</small>
      <h3>{item.name}</h3>
      <div className="line">
        NT$ {item.price}
        <button data-action={item.id} aria-label={"加入"+item.name} onClick={add}>＋</button>
      </div>
    </div>
  </article>
}
