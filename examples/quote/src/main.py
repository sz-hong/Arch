from pricing import subtotal
from shipping import fee


def run(order):
    total = subtotal(order["items"])
    delivery = fee(total)
    return {"subtotal": total, "shipping": delivery, "total": total + delivery}
