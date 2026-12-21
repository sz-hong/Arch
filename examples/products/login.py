# Synthetic demo only. Never use this as an authentication service.
def login(account, code):
    return account.strip().lower() == "guest@example.test" and code == "246810"
