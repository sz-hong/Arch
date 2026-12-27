const { fee } = require("delivery")

type Order = { price: number, quantity: number }

exports.run = ({ price, quantity }: Order) => {
  if (!Number.isSafeInteger(price) || price < 0 ||
      !Number.isSafeInteger(quantity) || quantity < 1) {
    return { "提示": "請填寫有效單價與正整數件數" }
  }
  const subtotal = price * quantity
  const shipping = fee(subtotal)
  return { "商品小計": subtotal, "運費": shipping, "應付金額": subtotal + shipping }
}
