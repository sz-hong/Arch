"""Fixed, offline candidates. The parent supplies a selected entry and bounded arguments."""
def stock(available, minimum):
    return "補貨" if available < minimum else "充足"


def total(*amounts):
    return str(sum(amounts))


def monthly(currency, amount, period):
    if currency not in ("TWD", "USD") or period not in ("年繳", "月繳"):
        return None
    divisor = 12 if period == "年繳" else 1
    cents = (amount * 100 + divisor // 2) // divisor
    return f"{currency} {cents // 100}.{cents % 100:02d} / 月（{period}）"


def compare(currency, annual, monthly_price):
    # Compare full years before formatting. Preserve the original billing terms.
    a = monthly(currency, annual, "年繳")
    b = monthly(currency, monthly_price, "月繳")
    if not a or not b:
        return None
    choice = "同價" if annual == monthly_price * 12 else ("年繳較低" if annual < monthly_price * 12 else "月繳較低")
    return f"{choice} · {a} · {b}"
