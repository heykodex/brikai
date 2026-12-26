import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import App from '../App'
import { createMockApi } from '../api/mock'
import { parseBlocks } from '../components/Markdown'

const fresh = (o = {}) => createMockApi({ tick: 0, ...o })

describe('first run', () => {
  it('asks for an API key and says it is saved inside the computer', async () => {
    render(<App api={fresh()} />)
    expect(await screen.findByRole('heading', { name: /Add your API key/ })).toBeInTheDocument()
    expect(screen.getByText(/saved inside your computer/i)).toBeInTheDocument()
    expect(screen.getByText(/not stored in any cloud storage/i)).toBeInTheDocument()
    expect(screen.getByText(/reset the key/i)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Connect' })).toBeDisabled()
  })

  it('shows Google\'s reason when the key is rejected and stays on the key screen', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.type(await screen.findByLabelText('Google Gemini API key'), 'short')
    await user.click(screen.getByRole('button', { name: 'Connect' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/API key not valid/)
    expect(screen.getByRole('heading', { name: /Add your API key/ })).toBeInTheDocument()
  })

  it('opens the chat screen once the key is accepted', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.type(await screen.findByLabelText('Google Gemini API key'), 'AIzaValidLookingKey')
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

describe('settings', () => {
  it('resets the key after confirmation and returns to the key screen', async () => {
    const user = userEvent.setup()
    const api = fresh({ signedIn: true })
    render(<App api={api} />)
    await user.click(await screen.findByRole('button', { name: 'Settings' }))
    const dialog = screen.getByRole('dialog')
    expect(within(dialog).getByText(/saved inside your computer/i)).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Reset Google Gemini key' }))
    expect(within(dialog).getByText(/Your chats and memory stay/)).toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Remove key' }))
    expect(await screen.findByRole('heading', { name: /Add your API key/ })).toBeInTheDocument()
    expect(await api.keyStatus()).toBe(false)
  })
})

describe('key storage', () => {
  it('tells the person where the key is stored', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true })} />)
    await user.click(await screen.findByRole('button', { name: 'Settings' }))
    const box = await screen.findByTestId('key-storage-gemini')
    expect(box).toHaveTextContent(/Stored in:\s*your system keychain/i)
    expect(box).not.toHaveTextContent(/less secure/i)
  })

  it('warns plainly when the key is only in a private file', async () => {
    const user = userEvent.setup()
    const api = fresh({ signedIn: true })
    const real = api.providers
    api.providers = async () => (await real()).map((p) => (p.id === 'gemini' ? { ...p, storage: { kind: 'file' as const, place: 'a private file in the app data folder', note: 'The system keychain is not available here.' } } : p))
    render(<App api={api} />)
    await user.click(await screen.findByRole('button', { name: 'Settings' }))
    const box = await screen.findByTestId('key-storage-gemini')
    expect(box).toHaveTextContent(/private file/i)
    expect(box).toHaveTextContent(/less secure/i)
    expect(box).toHaveTextContent(/keychain is not available/i)
  })

  it('mentions the secure store and the cloud on the key screen', async () => {
    render(<App api={fresh({ signedIn: false })} />)
    expect(await screen.findByText(/Credential Manager/)).toBeInTheDocument()
    expect(screen.getByText(/not stored in any cloud storage/i)).toBeInTheDocument()
    expect(screen.getByText(/reset the key/i)).toBeInTheDocument()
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
    act(() => api.bridge.askPermission('ServerScriptService/CoinService'))
    const dialog = await screen.findByRole('dialog', { name: 'Allow this change in Roblox Studio?' })
    expect(within(dialog).getByText('ServerScriptService/CoinService')).toBeInTheDocument()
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

  it('opens Brik Studio and says Studio is not connected', async () => {
    const user = userEvent.setup()
    render(<App api={signedIn()} />)
    await user.click(await screen.findByRole('button', { name: 'Brik Studio' }))
    expect(screen.getByRole('heading', { name: 'What should Brik change?' })).toBeInTheDocument()
    expect(screen.getByText(/Roblox Studio isn't connected/)).toBeInTheDocument()
    expect(screen.queryByText('Coming Soon')).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'How to connect' }))
    expect(screen.getByRole('dialog', { name: 'Roblox Studio' })).toBeInTheDocument()
  })
})

describe('Brik Studio chat', () => {
  const studioApp = () => fresh({ signedIn: true, studio: true })

  const ask = async (user: ReturnType<typeof userEvent.setup>, text: string) => {
    await user.click(await screen.findByRole('button', { name: 'Brik Studio' }))
    await user.type(screen.getByRole('textbox'), text)
    await user.keyboard('{Enter}')
  }

  const replied = () => waitFor(() => expect(screen.queryByLabelText('Brik is replying')).not.toBeInTheDocument())

  it('shows the connected place', async () => {
    const user = userEvent.setup()
    render(<App api={studioApp()} />)
    await user.click(await screen.findByRole('button', { name: 'Brik Studio' }))
    expect(await screen.findByText('Connected to Coin Rush')).toBeInTheDocument()
  })

  it('shows the diff and waits for the person before a change is made', async () => {
    const user = userEvent.setup()
    render(<App api={studioApp()} />)
    await ask(user, 'coins count twice, fix it')
    const dialog = await screen.findByRole('dialog', { name: 'Allow this change in Roblox Studio?' })
    expect(within(dialog).getByText('ServerScriptService/CoinService')).toBeInTheDocument()
    const diff = within(dialog).getByLabelText('Proposed change')
    expect(diff).toHaveTextContent('+ local collected = false')
    expect(diff).toHaveTextContent('- coin.Touched:Connect')
    // Until they answer, the step says it is waiting and no reply has been written.
    expect(screen.getByText(/waiting for your answer/)).toBeInTheDocument()
    expect(screen.queryByText(/Press Ctrl\+Z/)).not.toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Allow' }))
    await replied()
    expect(screen.getByText(/Press Ctrl\+Z in Studio to undo it\./)).toBeInTheDocument()
    const steps = screen.getByRole('list', { name: 'Actions in Roblox Studio' })
    expect(within(steps).getByText('Edited')).toBeInTheDocument()
    expect(within(steps).getByText('Read')).toBeInTheDocument()
    expect(within(steps).getByText('Count each coin once (+3 -1 lines)')).toBeInTheDocument()
  })

  it('records a declined change and tells the person nothing changed', async () => {
    const user = userEvent.setup()
    render(<App api={studioApp()} />)
    await ask(user, 'fix coins')
    const dialog = await screen.findByRole('dialog', { name: 'Allow this change in Roblox Studio?' })
    await user.click(within(dialog).getByRole('button', { name: 'Deny' }))
    await replied()
    expect(screen.getByText(/I haven't changed anything/)).toBeInTheDocument()
    expect(screen.getByText('Declined editing')).toBeInTheDocument()
  })

  it('explains it cannot work without Studio instead of pretending', async () => {
    const user = userEvent.setup()
    render(<App api={fresh({ signedIn: true })} />)
    await ask(user, 'fix coins')
    await replied()
    expect(screen.getByText(/can't reach Roblox Studio/)).toBeInTheDocument()
    expect(screen.getByText("Couldn't look at")).toBeInTheDocument()
    expect(screen.getByText('No Roblox Studio window is connected.')).toBeInTheDocument()
  })

  it('files the conversation under recents with a Studio mark, and reopens it in Studio', async () => {
    const user = userEvent.setup()
    render(<App api={studioApp()} />)
    await ask(user, 'fix coins')
    await user.click(within(await screen.findByRole('dialog', { name: 'Allow this change in Roblox Studio?' })).getByRole('button', { name: 'Allow' }))
    await replied()
    await user.click(screen.getByRole('button', { name: 'New chat' }))
    expect(screen.getByRole('heading', { name: 'What are we building?' })).toBeInTheDocument()
    const recents = screen.getByText('fix coins', { selector: 'button' })
    expect(within(recents).getByLabelText('Brik Studio chat')).toBeInTheDocument()
    await user.click(recents)
    expect(await screen.findByRole('heading', { name: 'fix coins' })).toBeInTheDocument()
    expect(screen.getByText('Connected to Coin Rush')).toBeInTheDocument()
  })

  it('keeps a normal chat free of Studio tools', async () => {
    const user = userEvent.setup()
    render(<App api={studioApp()} />)
    await user.type(await screen.findByRole('textbox'), 'hello')
    await user.keyboard('{Enter}')
    await screen.findByText(/preview build/)
    expect(screen.queryByRole('list', { name: 'Actions in Roblox Studio' })).not.toBeInTheDocument()
    expect(screen.queryByText('Connected to Coin Rush')).not.toBeInTheDocument()
  })
})


describe('providers', () => {
  const both = () => fresh({ signedIn: ['gemini', 'anthropic'] })

  it('lets the person pick a provider on the first screen and uses its name and company', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    expect(await screen.findByRole('radiogroup', { name: 'Provider' })).toBeInTheDocument()
    for (const n of ['Google Gemini', 'Anthropic Claude', 'OpenAI', 'DeepSeek', 'xAI Grok', 'Groq']) expect(screen.getByRole('radio', { name: new RegExp(n) })).toBeInTheDocument()
    await user.click(screen.getByRole('radio', { name: /Anthropic Claude/ }))
    await user.type(screen.getByLabelText('Anthropic Claude API key'), 'short')
    await user.click(screen.getByRole('button', { name: 'Connect' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/Anthropic rejected this API key/)
  })

  it('opens on the chosen provider with its own models', async () => {
    const user = userEvent.setup()
    render(<App api={fresh()} />)
    await user.click(await screen.findByRole('radio', { name: /Anthropic Claude/ }))
    await user.type(screen.getByLabelText('Anthropic Claude API key'), 'sk-ant-validlookingkey')
    await user.click(screen.getByRole('button', { name: 'Connect' }))
    await screen.findByRole('heading', { name: 'What are we building?' })
    expect(screen.getByLabelText('Model')).toHaveValue('claude-sonnet-4-5')
    expect(screen.queryByLabelText('Provider')).not.toBeInTheDocument()
    expect(screen.queryByLabelText('Effort')).not.toBeInTheDocument()
  })

  it('switches provider in the composer, loading that provider\'s models and hiding Effort where it does nothing', async () => {
    const user = userEvent.setup()
    render(<App api={both()} />)
    const provider = await screen.findByLabelText('Provider')
    expect(provider).toHaveValue('gemini')
    expect(screen.getByLabelText('Effort')).toBeInTheDocument()
    await user.selectOptions(provider, 'anthropic')
    await waitFor(() => expect(screen.getByLabelText('Model')).toHaveValue('claude-sonnet-4-5'))
    expect(screen.queryByLabelText('Effort')).not.toBeInTheDocument()
  })

  it('saves the provider with the chat and answers with it', async () => {
    const user = userEvent.setup()
    const api = both()
    render(<App api={api} />)
    await user.selectOptions(await screen.findByLabelText('Provider'), 'anthropic')
    await waitFor(() => expect(screen.getByLabelText('Model')).toHaveValue('claude-sonnet-4-5'))
    await user.type(screen.getByLabelText('Message'), 'hello')
    await user.click(screen.getByRole('button', { name: 'Send' }))
    expect(await screen.findByText(/claude-sonnet-4-5/)).toBeInTheDocument()
    const [chat] = await api.listChats()
    expect((await api.getChat(chat.id)).provider).toBe('anthropic')
    expect((await api.getSettings()).provider).toBe('anthropic')
  })

  it('adds a provider from Settings without leaving the app', async () => {
    const user = userEvent.setup()
    const api = fresh({ signedIn: true })
    render(<App api={api} />)
    await user.click(await screen.findByRole('button', { name: 'Settings' }))
    const dialog = screen.getByRole('dialog')
    expect(within(dialog).getByTestId('provider-groq')).toHaveTextContent('Not connected')
    await user.click(within(dialog).getByRole('button', { name: 'Add Groq key' }))
    await user.type(within(dialog).getByLabelText('Groq API key'), 'gsk_validlookingkey')
    await user.click(within(dialog).getByRole('button', { name: 'Connect' }))
    await waitFor(() => expect(within(dialog).getByTestId('provider-groq')).toHaveTextContent('Connected'))
    expect(await api.keyStatus()).toBe(true)
    await user.click(within(dialog).getByRole('button', { name: 'Close settings' }))
    expect(screen.getByLabelText('Provider')).toBeInTheDocument()
  })

  it('removing one provider keeps the app open on another', async () => {
    const user = userEvent.setup()
    const api = both()
    render(<App api={api} />)
    await user.click(await screen.findByRole('button', { name: 'Settings' }))
    const dialog = screen.getByRole('dialog')
    await user.click(within(dialog).getByRole('button', { name: 'Reset Google Gemini key' }))
    await user.click(within(dialog).getByRole('button', { name: 'Remove key' }))
    await waitFor(() => expect(within(dialog).getByTestId('provider-gemini')).toHaveTextContent('Not connected'))
    expect(screen.queryByRole('heading', { name: /Add your API key/ })).not.toBeInTheDocument()
    await user.click(within(dialog).getByRole('button', { name: 'Close settings' }))
    expect(screen.getByLabelText('Model')).toHaveValue('claude-sonnet-4-5')
  })
})
