"""引擎适配层：唯一允许调用 src 的位置。

红线固化：CDP 单实例锁、搜索/投递节流、连续失败中止、送达判据、去重键口径。
"""
from . import adapter

__all__ = ["adapter"]
