def todo(items, action, value):
    if action == "add":
        title = value.strip()
        if title:
            items.append([title, False])
    elif action == "toggle":
        index = int(value)
        items[index][1] = not items[index][1]
    elif action == "remove":
        items.pop(int(value))
    return items
