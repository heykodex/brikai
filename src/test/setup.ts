import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'

afterEach(cleanup)
// jsdom has no layout engine; the app only asks for these when scrolling.
Element.prototype.scrollIntoView = () => {}
