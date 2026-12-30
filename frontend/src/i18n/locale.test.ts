import { afterEach, describe, expect, it } from 'vitest'
import { i18n } from './index'
import { applyLanguage, installCrossTabLanguageSync } from './locale'

describe('cross-tab language sync', () => {
  afterEach(() => {
    localStorage.clear()
    applyLanguage('zh-CN')
  })

  it('updates i18n and document lang on messa.language storage events and stops after cleanup', () => {
    applyLanguage('zh-CN', 'zh-CN')
    const stop = installCrossTabLanguageSync()

    localStorage.setItem('messa.language', JSON.stringify({ language: 'en', effectiveLocale: 'en' }))
    window.dispatchEvent(new StorageEvent('storage', { key: 'messa.unrelated' }))
    expect(i18n.language).toBe('zh-CN')
    expect(document.documentElement.lang).toBe('zh-CN')

    window.dispatchEvent(new StorageEvent('storage', { key: 'messa.language' }))
    expect(i18n.language).toBe('en')
    expect(document.documentElement.lang).toBe('en')

    stop()
    localStorage.setItem('messa.language', JSON.stringify({ language: 'zh-CN', effectiveLocale: 'zh-CN' }))
    window.dispatchEvent(new StorageEvent('storage', { key: 'messa.language' }))
    expect(i18n.language).toBe('en')
  })
})
