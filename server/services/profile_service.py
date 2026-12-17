"""Profile 服务：校验 key/必填/城市码，CRUD 经 repo 落库，activate 唯一 current。

城市码校验复用 boss.CITY_CODES（经 adapter 暴露），不在本层复制字典。
"""
from ..data import repository as repo


class ProfileValidationError(ValueError):
    pass


def _city_codes():
    from ..engine import adapter
    return adapter.boss.CITY_CODES


def validate(profile):
    """校验必填字段与城市码；不通过抛 ProfileValidationError。"""
    if not isinstance(profile, dict):
        raise ProfileValidationError("profile 必须是对象")
    key = (profile.get("key") or "").strip()
    if not key:
        raise ProfileValidationError("缺少 key")
    if not profile.get("queries"):
        raise ProfileValidationError("缺少 queries")
    cities = profile.get("cities") or ["深圳"]
    codes = _city_codes()
    for c in cities:
        if c not in codes:
            raise ProfileValidationError("未知城市: %s" % c)
    return True


def list_profiles():
    return repo.list_profiles()


def get_profile(key):
    d = repo.get_profile(key)
    if d is None:
        return None
    return d


def create_profile(key, label, data):
    validate(data if data.get("key") == key else dict(data, key=key))
    return repo.upsert_profile(key, label or data.get("label", ""), data)


def update_profile(key, data):
    validate(data if data.get("key") == key else dict(data, key=key))
    return repo.upsert_profile(key, data.get("label", ""), data)


def delete_profile(key):
    return repo.delete_profile(key)


def activate(key):
    if repo.get_profile(key) is None:
        raise ProfileValidationError("profile 不存在: %s" % key)
    return repo.activate_profile(key)


def current():
    return repo.current_profile()
