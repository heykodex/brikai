import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import App from '../App'
import { createMockApi } from '../api/mock'
import { parseBlocks } from '../components/Markdown'

const fresh = (o = {}) => createMockApi({ tick: 0, ...o })

describe('first run', () => {
  it('asks for a Gemini key and says it is saved inside the computer', async () => {
    render(<App api={fresh()} />)
    expect(await screen.findByRole('heading', { name: /Add your Gemini API key/ })).toBeInTheDocument()
    expect(screen.getByText(/saved inside your computer/i)).toBeInTheDocument()
    expect(screen.getByText(/not stored in any cloud storage/i)).toBeInTheDocument()
    expect(screen.getByText(/reset the key/i)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Connect' })).toBeDisabled()
  })

  it('shows Google\'s reason when the key is rejected and stays on the key screen', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.type(await screen.findByLabelText('Gemini API key'), 'short')
    await user.click(screen.getByRole('button', { name: 'Connect' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/API key not valid/)
    expect(screen.getByRole('heading', { name: /Add your Gemini API key/ })).toBeInTheDocument()
  })

  it('opens the chat screen once the key is accepted', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.type(await screen.findByLabelText('Gemini API key'), 'AIzaValidLookingKey')
    await user.click(screen.getByRole('button', { name: 'Connect' }))
    expect(await screen.findByRole('heading', { name: 'What are we building?' })).toBeInTheDocument()
  })

  it('skips the key screen when a key is already saved', async () => {
    render(<App api={fresh({ signedIn: true })} />)
    expect(await screen.findByLabelText('Message')).toBeInTheDocument()
  })
})

describe('chatting', () => {
  it('sends a message, streams the reply, and lists the chat under Recents', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true })} />)
    await user.type(await screen.findByLabelText('Message'), 'Make a sprint button{enter}')
    expect(await screen.findByText(/preview build/)).toBeInTheDocument()
    const recents = screen.getByRole('complementary', { name: 'Sidebar' })
    expect(await within(recents).findByRole('button', { name: 'Make a sprint button' })).toBeInTheDocument()
  })

  it('keeps chats in the sidebar and reopens them', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true, demo: true })} />)
    const side = await screen.findByRole('complementary', { name: 'Sidebar' })
    await user.click(within(side).getByRole('button', { name: 'Sprint and stamina system' }))
    expect(await screen.findByRole('heading', { name: 'Sprint and stamina system' })).toBeInTheDocument()
    await user.click(within(side).getByRole('button', { name: 'Delete chat Sprint and stamina system' }))
    await waitFor(() => expect(within(side).queryByRole('button', { name: 'Sprint and stamina system' })).toBeNull())
  })

  it('adds a file to the chat context and lets you remove it', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true })} />)
    const input = await screen.findByTestId('file-input')
    await user.upload(input, new File(['print("hi")'], 'Coin.luau', { type: '' }))
    const list = await screen.findByRole('list', { name: 'Files in this chat' })
    expect(within(list).getByText('Coin.luau')).toBeInTheDocument()
    await user.click(within(list).getByRole('button', { name: 'Remove Coin.luau' }))
    await waitFor(() => expect(screen.queryByRole('list', { name: 'Files in this chat' })).toBeNull())
  })

  it('shows why a file was refused', async () => {
    const user = userEvent.setup({ applyAccept: false })
    render(<App api={fresh({ signedIn: true })} />)
    await user.upload(await screen.findByTestId('file-input'), new File(['MZ'], 'tool.exe'))
    expect(await screen.findByRole('alert')).toHaveTextContent(/can't be added/)
  })

  it('switches model and effort', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true })} />)
    await user.selectOptions(await screen.findByLabelText('Model'), 'gemini-2.5-pro')
    await user.selectOptions(screen.getByLabelText('Effort'), 'high')
    expect(screen.getByLabelText('Model')).toHaveValue('gemini-2.5-pro')
    expect(screen.getByLabelText('Effort')).toHaveValue('high')
  })

  it('offers Work only as a disabled option for now', async () => {
    render(<App api={fresh({ signedIn: true })} />)
    expect(await screen.findByRole('button', { name: 'Work' })).toBeDisabled()
  })
})

describe('memory and search', () => {
  it('adds and deletes memory notes', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true })} />)
    await user.click(await screen.findByRole('button', { name: 'Memory' }))
    await user.type(screen.getByLabelText('New memory'), 'I use Rojo')
    await user.click(screen.getByRole('button', { name: 'Save' }))
    expect(await screen.findByText('I use Rojo')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Delete memory: I use Rojo' }))
    await waitFor(() => expect(screen.queryByText('I use Rojo')).toBeNull())
  })

  it('searches previous chats', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true, demo: true })} />)
    await user.click(await screen.findByRole('button', { name: 'Search' }))
    await user.type(screen.getByLabelText('Search your chats'), 'datastore')
    expect(await screen.findByText('DataStore for player inventory')).toBeInTheDocument()
  })
})

describe('Brik Studio', () => {
  it('shows the screenshot with Coming Soon and the free-of-cost note', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true })} />)
    await user.click(await screen.findByRole('button', { name: 'Brik Studio' }))
    expect(screen.getByRole('img', { name: /inside Roblox Studio/ })).toBeInTheDocument()
    expect(screen.getByText('Coming Soon')).toBeInTheDocument()
    expect(screen.getByText("Don't worry, it would also be free of cost ; )")).toBeInTheDocument()
  })
})

describe('settings', () => {
  it('resets the key after confirmation and returns to the key screen', async () => {
    const user = userEvent.setup()
    const api = fresh({ signedIn: true })
    render(<App api={api} />)
    await user.click(await screen.findByRole('button', { name: 'Settings' }))
    const dialog = screen.getByRole('dialog')
    expect(within(dialog).getByText(/saved inside your computer/i)).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Reset API key' }))
    expect(within(dialog).getByText(/Your chats and memory stay/)).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Reset key' }))
    expect(await screen.findByRole('heading', { name: /Add your Gemini API key/ })).toBeInTheDocument()
    expect(await api.keyStatus()).toBe(false)
  })
})

describe('markdown', () => {
  it('parses paragraphs, lists and fenced code, including an unclosed fence mid-stream', () => {
    const blocks = parseBlocks('Hello **world**\n\n- a\n- b\n\n1. one\n\n```luau\nprint(1)\n```\n\n```lua\nlocal x')
    expect(blocks.map((b) => b.type)).toEqual(['p', 'ul', 'ol', 'code', 'code'])
    expect(blocks[3]).toMatchObject({ lang: 'luau', code: 'print(1)' })
    expect(blocks[4]).toMatchObject({ lang: 'lua', code: 'local x' })
  })
})

describe('Roblox Studio connection', () => {
  const signedIn = () => fresh({ signedIn: true })

  it('shows Studio as not connected, with steps to connect', async () => {
    const user = userEvent.setup()
    render(<App api={signedIn()} />)
    const status = await screen.findByRole('button', { name: /Roblox Studio/ })
    expect(status).toHaveTextContent('Not connected')
    await user.click(status)
    const dialog = screen.getByRole('dialog', { name: 'Roblox Studio' })
    expect(within(dialog).getByText(/Install the Brik Connector plugin/)).toBeInTheDocument()
    expect(within(dialog).getByText(/listening on this computer only, on port 38917/)).toBeInTheDocument()
  })

  it('asks the person to compare the code, and connects once they approve', async () => {
    const user = userEvent.setup()
    const api = signedIn()
    render(<App api={api} />)
    await screen.findByRole('button', { name: /Roblox Studio/ })
    act(() => api.bridge.startPairing('4821'))
    const dialog = await screen.findByRole('dialog', { name: 'Connect Roblox Studio?' })
    expect(within(dialog).getByText('4821')).toBeInTheDocument()
    expect(within(dialog).getByText('Coin Rush')).toBeInTheDocument()
    expect(within(dialog).getByText(/shows this same code/)).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Approve' }))
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Connect Roblox Studio?' })).not.toBeInTheDocument())
    expect(screen.getByRole('button', { name: /Roblox Studio/ })).toHaveTextContent('Connected')
  })

  it('stays disconnected when the person denies the pairing', async () => {
    const user = userEvent.setup()
    const api = signedIn()
    render(<App api={api} />)
    await screen.findByRole('button', { name: /Roblox Studio/ })
    act(() => api.bridge.startPairing())
    await user.click(await screen.findByRole('button', { name: 'Deny' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    expect(screen.getByRole('button', { name: /Roblox Studio/ })).toHaveTextContent('Not connected')
  })

  it('shows the connection details and disconnects', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true, studio: true })} />)
    const status = await screen.findByRole('button', { name: /Roblox Studio/ })
    await waitFor(() => expect(status).toHaveTextContent('Connected'))
    await user.click(status)
    const dialog = screen.getByRole('dialog', { name: 'Roblox Studio' })
    for (const label of ['Connection type', 'Connected app', 'Connection ID', 'Time elapsed', 'Plugin version']) expect(within(dialog).getByText(label)).toBeInTheDocument()
    expect(within(dialog).getByText('Desktop')).toBeInTheDocument()
    expect(within(dialog).getByText('c0nn-3ct1-0n1d')).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Disconnect' }))
    await waitFor(() => expect(screen.getByRole('button', { name: /Roblox Studio/ })).toHaveTextContent('Not connected'))
  })

  it('asks for permission in the app and closes when answered', async () => {
    const user = userEvent.setup()
    const api = fresh({ signedIn: true, studio: true })
    render(<App api={api} />)
    await screen.findByRole('button', { name: /Roblox Studio/ })
    act(() => api.bridge.askPermission('ServerScriptService.CoinService'))
    const dialog = await screen.findByRole('dialog', { name: 'Allow this change in Roblox Studio?' })
    expect(within(dialog).getByText('ServerScriptService.CoinService')).toBeInTheDocument()
    expect(within(dialog).getByText(/open in Studio/)).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Allow' }))
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
  })

  it('closes the permission prompt when Studio answers it first', async () => {
    const api = fresh({ signedIn: true, studio: true })
    render(<App api={api} />)
    await screen.findByRole('button', { name: /Roblox Studio/ })
    act(() => api.bridge.askPermission())
    await screen.findByRole('dialog', { name: 'Allow this change in Roblox Studio?' })
    act(() => { api.bridge.resolvePermission('perm-1', true) })
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
  })

  it('keeps Brik Studio as a coming-soon page', async () => {
    const user = userEvent.setup()
    render(<App api={signedIn()} />)
    await user.click(await screen.findByRole('button', { name: 'Brik Studio' }))
    expect(screen.getByText('Coming Soon')).toBeInTheDocument()
  })
})
