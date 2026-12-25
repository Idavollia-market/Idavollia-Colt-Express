/**
 * 《柯尔特快车》沙盒面板
 *
 * 职责：按宿主下发的裁剪投影绘制列车、席位、手牌与只读检视，并在参战态提交动作。
 * 约束：面板只预填行动，宿主确认后提交；暗牌与钱袋面额只显示投影里已经给出的内容。
 */

const stage = document.querySelector('#stage')
const banner = document.querySelector('#banner')
const seatsEl = document.querySelector('#seats')
const trainEl = document.querySelector('#train')
const piles = document.querySelector('#piles')
const choices = document.querySelector('#choices')
const handEl = document.querySelector('#hand')
const inspect = document.querySelector('#inspect')
const queue = document.querySelector('#queue')
const queueArt = document.querySelector('#queue-art')
const queueTitle = document.querySelector('#queue-title')
const queueDetail = document.querySelector('#queue-detail')
const queueSkip = document.querySelector('#queue-skip')
const flyers = document.querySelector('#flyers')
const detail = document.querySelector('#detail')
const detailArt = document.querySelector('#detail-art')
const detailText = document.querySelector('#detail-text')

let view
let readOnly = false
let busy = false
let autoHeight = false
let pickedTargets = []
let flyNodes = []

const scheduler = window.AtpSandboxMotion
  ? window.AtpSandboxMotion.createSandboxMotionScheduler({
      root: stage,
      onGroup({ mode, groupIndex, totalGroups, cues, anchors }) {
        flyNodes.forEach((node) => node.remove())
        flyNodes = []
        const cue = cues.find((item) => item.title || item.card_asset) || cues[0]
        const asset = cue?.card_asset || cue?.subject?.asset_id
        queueArt.hidden = !asset
        if (asset) queueArt.src = assetUrl(asset)
        queueTitle.textContent = `${cue?.title || cue?.kind || '演出'} ${groupIndex + 1}/${totalGroups}`
        queueDetail.textContent = cue?.detail || (mode === 'queue' ? '劫掠结算' : '')
        queue.hidden = false
        for (const item of cues) {
          if (!item.from && !item.to) continue
          const node = window.AtpSandboxMotion.spawnFlyer(flyers, anchors, item, assetUrl)
          if (node) flyNodes.push(node)
        }
        reportHeight()
      },
      onComplete() {
        queue.hidden = true
        flyNodes.forEach((node) => node.remove())
        flyNodes = []
        reportHeight()
      },
    })
  : null

function assetUrl(id) {
  const loot = /^(?:loot|icon)_(purse|jewel|strongbox|mailbag)$/.exec(id)
  if (loot) return `./assets/loot-${loot[1]}.svg`
  const filename = !id || id === 'back' ? 'card-back' : id.replaceAll('_', '-')
  return `./assets/${filename}.webp`
}

function publicState() {
  return view?.public_state || {}
}

function canSubmit() {
  return !readOnly && !busy && Array.isArray(view?.allowed_actions) && view.allowed_actions.length > 0
}

function hasAction(type) {
  return canSubmit() && view.allowed_actions.some((action) => action.action_type === type)
}

function seatName(id) {
  return view?.players?.find((seat) => seat.actor_id === id)?.display_name || id
}

function reportHeight() {
  if (!autoHeight) return
  const stageHeight = stage ? stage.getBoundingClientRect().height : 0
  const queueHeight = queue && !queue.hidden ? queue.getBoundingClientRect().height + 12 : 0
  const height = Math.ceil(stageHeight + queueHeight)
  if (Number.isFinite(height) && height > 0) {
    parent.postMessage({ type: 'resize', height }, '*')
  }
}

const actions = window.AtpActions.connect({
  onState(state) {
    busy = state.busy
    pickedTargets = state.action_type === 'resolve_target' && Array.isArray(state.payload?.target_ids)
      ? state.payload.target_ids : []
    render()
  },
})

function prepare(actionType, payload) {
  if (!hasAction(actionType)) return
  if (scheduler) scheduler.preempt()
  actions.update(actionType, payload)
}

function showDetail(asset, text) {
  const img = document.createElement('img')
  img.src = assetUrl(asset)
  img.alt = text || ''
  detailArt.replaceChildren(img)
  detailText.textContent = text || ''
  detail.showModal()
}

function glyphKind(kind) {
  if (String(kind).startsWith('whiskey')) return 'whiskey'
  return LOOT_LABEL[kind] ? kind : 'purse'
}

function cardButton(asset, title, note, onClick, hot) {
  const button = document.createElement('button')
  button.type = 'button'
  button.className = hot ? 'card hot' : 'card'
  const img = document.createElement('img')
  img.src = assetUrl(asset)
  img.alt = title || ''
  const caption = document.createElement('small')
  caption.textContent = title || ''
  button.append(img, caption)
  button.addEventListener('click', () => {
    if (onClick) onClick()
    else showDetail(asset, note || title)
  })
  return button
}

const MODE_LABEL = {
  base: '经典基础版',
  stagecoach: '车马飞渡扩展',
  marshal: '警匪风云扩展',
  full: '完整双扩展',
}

const CHAR_NAME = {
  belle: '贝尔',
  cheyenne: '夏安',
  django: '姜戈',
  doc: '酒徒医生',
  ghost: '幽灵',
  tuco: '图科',
  mei: '梅',
  marshal: '山姆警长',
}

const ACTION_LABEL = {
  move: '移动',
  floor: '上下层',
  shoot: '射击',
  punch: '拳击',
  rob: '劫掠',
  move_marshal: '调动警长',
  ride: '骑乘',
  brilliant_idea: '奇思妙想',
  marshal_move: '警长移动',
  marshal_sprint: '警长奔袭',
  marshal_floor: '警长上下层',
  marshal_shoot: '双枪射击',
  marshal_arrest: '逮捕入狱',
  marshal_ride: '警长策马',
  bullet: '中弹卡',
}

const HOSTAGE_META = {
  priest: { name: '牧师人质', asset: 'hostage_priest', detail: '终局 $900，持有期间每轮起手少抓 1 张牌。' },
  old_lady: { name: '老妇人质', asset: 'hostage_old_lady', detail: '终局稳拿 $700 赎金。' },
  poker: { name: '赌徒人质', asset: 'hostage_poker', detail: '终局 $250，且你每持有一个钱袋额外 +$150。' },
  photographer: { name: '摄影师人质', asset: 'hostage_photographer', detail: '终局 $200，且你每持有一颗宝石额外 +$200。' },
  banker: { name: '银行家人质', asset: 'hostage_banker', detail: '终局 $1000，若同时持有保险箱额外 +$250。' },
  teacher: { name: '女教师人质', asset: 'hostage_teacher', detail: '终局 $800，若整局未中弹额外 +$200。' },
  poodle: { name: '贵宾犬人质', asset: 'hostage_poodle', detail: '终局 $1000，绑架时立刻吃 1 张中立子弹。' },
  countess: { name: '伯爵夫人人质', asset: 'hostage_countess', detail: '终局 $500，终局位于车头或驿马车额外 +$300。' },
}

const ROUND_CARDS = {
  r_angry: { name: '愤怒的警长', asset: 'round_angry_marshal', detail: '轮末警长向车头车顶开火并向车尾移动 1 节。' },
  r_tunnels: { name: '双隧道穿越', asset: 'round_tunnels', detail: '连续驶入山体隧道，多个回合背面暗置出牌，无轮末事件。' },
  r_swivel: { name: '旋转吊臂', asset: 'round_swivel_arm', detail: '轮末铁轨吊臂横扫，车顶所有匪徒被扫至车尾车顶。' },
  r_bridge: { name: '峡谷高桥', asset: 'round_bridge', detail: '疾驰通过高桥，节奏紧凑，无轮末事件。' },
  r_braking: { name: '紧急刹车', asset: 'round_braking', detail: '轮末列车急刹，车顶所有匪徒惯性向车头前滑 1 节。' },
  r_take_all: { name: '天降财宝', asset: 'round_take_it_all', detail: '轮末警长所在车厢额外掉落一颗 $500 宝石。' },
  r_rebellion: { name: '乘客反抗', asset: 'round_rebellion', detail: '轮末车厢内所有匪徒遭乘客反击，各吃 1 张中立子弹。' },
  r_stagecoach_rush: { name: '马车急驰', asset: 'round_stagecoach_rush', detail: '轮末驿马车向车尾移动 1 节，霰弹枪守卫压制同车顶匪徒。' },
  r_whiskey_party: { name: '威士忌补给', asset: 'round_whiskey_party', detail: '轮末车厢内匪徒各补充 1 瓶普通威士忌。' },
  r_prison_break: { name: '囚车暴动', asset: 'round_prison_break', detail: '轮末囚车内匪徒趁乱越狱至车尾车顶！' },
  r_marshal_fury: { name: '警长怒火', asset: 'round_marshal_fury', detail: '轮末与警长同车厢的匪徒各吃 1 张中立子弹。' },
  s_pickpocket: { name: '终点站·顺手牵羊', asset: 'station_pickpocketing', detail: '终局前独自留在车厢或车顶的匪徒各得 1 个 $250 钱袋。' },
  s_revenge: { name: '终点站·警长复仇', asset: 'station_revenge', detail: '终局前车头车顶的匪徒各自丢失 1 个最值钱的钱袋。' },
  s_hostage: { name: '终点站·车长赎金', asset: 'station_hostage', detail: '终局前留在车头（内或顶）的每位匪徒获得 $250 赎金。' },
  s_stagecoach: { name: '终点站·驿马突围', asset: 'station_stagecoach', detail: '终局前留在驿马车上的每位匪徒获得 $300 突围赏金。' },
  s_prison: { name: '终点站·铁窗押解', asset: 'station_prison', detail: '终局前仍在囚车中的匪徒失去 1 件战利品。' },
}

function seatCharacter(actorId) {
  return (publicState().seats || []).find((seat) => seat.actor_id === actorId)?.character || null
}

function charPortrait(charCode) {
  return charCode ? `char_${charCode}` : 'char_ghost'
}

function charName(charCode, fallback) {
  return CHAR_NAME[charCode] || fallback || ''
}

function actionAsset(actionCode, charCode) {
  if (!actionCode) return 'back'
  if (actionCode.startsWith('marshal_')) return `act_${actionCode}`
  if (actionCode === 'bullet') return 'act_neutral_bullet'
  const owner = charCode || 'belle'
  if (actionCode === 'move_marshal') return `act_${owner}_marshal`
  if (actionCode === 'brilliant_idea') return `act_${owner}_idea`
  return `act_${owner}_${actionCode}`
}

function locLabel(key, prisonCar) {
  if (!key) return '待入场'
  if (key === 'sc_in') return '驿马车内'
  if (key === 'sc_rf') return '驿马车顶'
  const match = /^c(\d+)_(in|rf)$/.exec(key)
  if (!match) return key
  const car = Number(match[1])
  const floor = match[2] === 'rf' ? '顶' : '内'
  const carName = car === 0 ? '车头' : prisonCar === car ? '囚车' : `${car}号车厢`
  return `${carName}${floor}`
}

function robOptionMeta(code) {
  const key = String(code || '')
  if (key === 'loot_purse') return { kind: 'purse', label: '钱袋' }
  if (key === 'loot_jewel') return { kind: 'jewel', label: '宝石' }
  if (key === 'loot_strongbox') return { kind: 'strongbox', label: '保险箱' }
  if (key === 'loot_mailbag') return { kind: 'mailbag', label: '邮袋' }
  if (key === 'loot_whiskey_normal') return { kind: 'whiskey', label: '普通威士忌' }
  if (key === 'loot_whiskey_old') return { kind: 'whiskey', label: '陈年威士忌' }
  const hostageCode = key.replace(/^hostage_(?:hostage_)?/, '')
  const meta = HOSTAGE_META[hostageCode]
  if (meta) {
    return { kind: null, label: `绑架${meta.name}`, asset: meta.asset, detail: meta.detail }
  }
  return { kind: null, label: key, asset: 'back', detail: key }
}

function renderBanner() {
  const state = publicState()
  const roundIds = state.round_cards || []
  const currentRound = ROUND_CARDS[roundIds[roundIds.length - 1]]
  const slotLabel = typeof state.slot_index === 'number'
    ? (state.round_slots || [])[state.slot_index] || ''
    : ''
  banner.replaceChildren()
  const copy = document.createElement('div')
  const title = document.createElement('h1')
  title.textContent = MODE_LABEL[state.mode] || '柯尔特快车'
  const summary = document.createElement('p')
  summary.textContent = state.summary || '等待开局'
  copy.append(title, summary)
  const meta = document.createElement('div')
  meta.textContent = [
    currentRound ? `第 ${view?.round_num || 1}/5 轮 · ${currentRound.name}` : '',
    slotLabel,
    readOnly ? '只读' : '',
  ].filter(Boolean).join(' · ')
  banner.append(copy, meta)
}

function renderSeats() {
  const state = publicState()
  const pending = state.pending || {}
  const targets = new Set(pending.targets || [])
  const seats = Array.isArray(state.seats) && state.seats.length > 0
    ? state.seats
    : (view?.players || []).map((player) => ({ actor_id: player.actor_id }))
  seatsEl.replaceChildren()
  for (const seat of seats) {
    const portrait = charPortrait(seat.character)
    const roleName = charName(seat.character, seatName(seat.actor_id))
    const loc = locLabel(seat.loc, state.prison_car)
    const button = document.createElement('button')
    button.type = 'button'
    button.className = 'seat'
    button.dataset.anchor = `seat:${seat.actor_id}`
    if (seat.actor_id === view.active_speaker_id) button.classList.add('active')
    if (seat.imprisoned) button.classList.add('dim')
    if (targets.has(seat.actor_id)) button.classList.add('hot')
    const img = document.createElement('img')
    img.src = assetUrl(portrait)
    img.alt = roleName
    const caption = document.createElement('small')
    caption.textContent = `${seatName(seat.actor_id)} · ${loc}`
    button.append(img, caption)
    button.addEventListener('click', () => {
      if (pending.kind === 'target' && targets.has(seat.actor_id) && hasAction('resolve_target')) {
        if ((pending.max_targets || 1) <= 1) {
          prepare('resolve_target', { target_id: seat.actor_id })
          return
        }
        pickedTargets = pickedTargets.includes(seat.actor_id)
          ? pickedTargets.filter((id) => id !== seat.actor_id)
          : pickedTargets.concat(seat.actor_id).slice(0, pending.max_targets)
        if (pickedTargets.length) prepare('resolve_target', { target_ids: pickedTargets })
        else actions.cancel()
        renderChoices()
        return
      }
      showDetail(portrait, `${CHAR_NAME[seat.character] || ''} ${loc}`.trim())
    })
    seatsEl.append(button)
  }
}

function floorBackdrop(car, floor) {
  const state = publicState()
  if (car === 'sc') return floor === 'rf' ? 'roof_stagecoach' : 'floor_stagecoach'
  if (car === 0) return floor === 'rf' ? 'roof_loco' : 'floor_loco'
  if (state.prison_car === car) return floor === 'rf' ? 'roof_prison' : 'floor_prison'
  return floor === 'rf' ? 'roof_wagon' : `floor_wagon_${((car - 1) % 5) + 1}`
}

function occupants(key) {
  return (publicState().seats || []).filter((seat) => seat.loc === key)
}

const LOOT_LABEL = {
  purse: '钱袋',
  jewel: '宝石',
  strongbox: '保险箱',
  mailbag: '邮袋',
  whiskey: '威士忌',
  whiskey_normal: '威士忌',
  whiskey_old: '威士忌',
}

function lootGlyph(kind) {
  const icon = document.createElement('img')
  icon.className = 'glyph'
  icon.src = `./assets/loot-${glyphKind(kind)}.svg`
  icon.alt = ''
  return icon
}

function lootChip(kind, count) {
  const button = document.createElement('button')
  button.type = 'button'
  button.className = 'token loot-chip'
  const name = LOOT_LABEL[kind] || '战利品'
  button.append(lootGlyph(kind))
  const caption = document.createElement('small')
  caption.textContent = count > 1 ? `${name}×${count}` : name
  button.append(caption)
  button.addEventListener('click', (event) => {
    event.stopPropagation()
    const icon = lootGlyph(kind)
    icon.classList.add('detail-glyph')
    detailArt.replaceChildren(icon)
    detailText.textContent = count > 1 ? `${name} × ${count}` : name
    detail.showModal()
  })
  return button
}

function renderFloor(key, title, backdrop, level) {
  const state = publicState()
  const pending = state.pending || {}
  const hot = pending.kind === 'move' && (pending.dests || []).includes(key)
  const floor = document.createElement('div')
  floor.className = `floor ${level}${hot ? ' hot' : ''}`
  floor.dataset.anchor = `custom:${key}`
  floor.style.backgroundImage = `linear-gradient(rgba(20,10,6,.28), rgba(20,10,6,.38)), url("${assetUrl(backdrop)}")`
  const label = document.createElement('div')
  label.className = 'label'
  label.textContent = title
  const tokens = document.createElement('div')
  tokens.className = 'tokens'
  if (state.npc_marshal_car != null && key === `c${state.npc_marshal_car}_in`) {
    tokens.append(tokenButton('token_sheriff', '警长', null))
  }
  if (state.shotgun_loc === key) tokens.append(tokenButton('card_rider_shotgun', '守卫', null))
  for (const seat of occupants(key)) {
    tokens.append(tokenButton(charPortrait(seat.character), charName(seat.character, seatName(seat.actor_id)), seat.actor_id))
  }
  const loot = document.createElement('div')
  loot.className = 'loot'
  const counts = state.map_loot?.[key] || {}
  for (const [kind, count] of Object.entries(counts)) {
    if (!count) continue
    loot.append(lootChip(kind, count))
  }
  if (key === 'sc_in' && state.map_loot?.sc_hostages?.count) {
    const count = state.map_loot.sc_hostages.count
    const topAsset = HOSTAGE_META[state.map_loot.sc_hostages.top]?.asset || 'hostage_banker'
    const chip = tokenButton(topAsset, count > 1 ? `人质×${count}` : '人质', null)
    chip.classList.add('loot-chip')
    loot.append(chip)
  }
  floor.append(label, tokens, loot)
  if (hot && hasAction('resolve_move')) {
    floor.addEventListener('click', () => prepare('resolve_move', { dest: key }))
  }
  return floor
}

function tokenButton(asset, label, actorId) {
  const button = document.createElement('button')
  button.type = 'button'
  button.className = 'token'
  const img = document.createElement('img')
  img.src = assetUrl(asset)
  img.alt = label
  const caption = document.createElement('small')
  caption.textContent = label
  button.append(img, caption)
  button.addEventListener('click', (event) => {
    event.stopPropagation()
    const pending = publicState().pending || {}
    if (actorId && pending.kind === 'target' && (pending.targets || []).includes(actorId) && hasAction('resolve_target')) {
      if ((pending.max_targets || 1) <= 1) prepare('resolve_target', { target_id: actorId })
      else {
        pickedTargets = pickedTargets.includes(actorId)
          ? pickedTargets.filter((id) => id !== actorId)
          : pickedTargets.concat(actorId).slice(0, pending.max_targets)
        if (pickedTargets.length) prepare('resolve_target', { target_ids: pickedTargets })
        else actions.cancel()
        renderChoices()
      }
      return
    }
    showDetail(asset, label)
  })
  return button
}

function renderCar(roof, inside) {
  const car = document.createElement('div')
  car.className = 'car'
  car.append(roof, inside)
  return car
}

function carSpacer() {
  const spacer = document.createElement('div')
  spacer.className = 'car-spacer'
  return spacer
}

function renderTrain() {
  const state = publicState()
  const cars = Math.max(Number(state.num_cars) || 0, 1)
  trainEl.replaceChildren()
  if (state.stagecoach_pos != null) {
    const coachLane = document.createElement('div')
    coachLane.className = 'lane coach-lane'
    const coachIndex = Number(state.stagecoach_pos)
    for (let car = 0; car < cars; car += 1) {
      if (car === coachIndex) {
        coachLane.append(renderCar(
          renderFloor('sc_rf', '驿马车顶', floorBackdrop('sc', 'rf'), 'roof'),
          renderFloor('sc_in', '驿马车内', floorBackdrop('sc', 'in'), 'inside'),
        ))
      } else {
        coachLane.append(carSpacer())
      }
    }
    trainEl.append(coachLane)
  }
  const trainLane = document.createElement('div')
  trainLane.className = 'lane train-lane'
  for (let car = 0; car < cars; car += 1) {
    const name = car === 0 ? '车头' : state.prison_car === car ? '囚车' : `${car}号车厢`
    trainLane.append(renderCar(
      renderFloor(`c${car}_rf`, `${name}顶`, floorBackdrop(car, 'rf'), 'roof'),
      renderFloor(`c${car}_in`, `${name}内`, floorBackdrop(car, 'in'), 'inside'),
    ))
  }
  trainEl.append(trainLane)
}

function renderPiles() {
  const state = publicState()
  piles.replaceChildren()
  const rounds = document.createElement('div')
  const roundTitle = document.createElement('strong')
  roundTitle.textContent = '回合牌'
  const roundRow = document.createElement('div')
  roundRow.id = 'rounds'
  const shownRounds = state.round_cards || []
  for (let i = 0; i < 5; i += 1) {
    const roundId = shownRounds[i]
    const meta = roundId ? ROUND_CARDS[roundId] : null
    if (!meta) {
      roundRow.append(cardButton('back', `第${i + 1}轮`, '尚未翻开'))
    } else {
      const slotsText = i === shownRounds.length - 1 && Array.isArray(state.round_slots)
        ? `${state.round_slots.join(' → ')}。`
        : ''
      roundRow.append(cardButton(meta.asset, meta.name, `${meta.name}。${slotsText}${meta.detail}`))
    }
  }
  rounds.append(roundTitle, roundRow)

  const stack = document.createElement('div')
  const stackTitle = document.createElement('strong')
  stackTitle.textContent = '行动牌堆'
  const stackRow = document.createElement('div')
  stackRow.id = 'stack'
  stackRow.dataset.anchor = 'custom:action_stack'
  const ghost = state.ghost_can_hide && hasAction('play_hidden')
  if (ghost) stackRow.classList.add('drop', 'hot')
  for (const entry of state.action_stack || []) {
    const who = seatName(entry.actor_id)
    if (!entry.hidden && entry.action) {
      const label = ACTION_LABEL[entry.action] || entry.action
      const asset = actionAsset(entry.action, seatCharacter(entry.actor_id))
      stackRow.append(cardButton(asset, `${who} ${label}`, label))
    } else {
      stackRow.append(cardButton('back', `${who} 暗牌`, '待劫掠阶段翻开'))
    }
  }
  if (!(state.action_stack || []).length) {
    const empty = document.createElement('small')
    empty.textContent = ghost ? '幽灵可把选中的手牌暗置到这里' : '本轮还没有行动牌'
    stackRow.append(empty)
  }
  stack.append(stackTitle, stackRow)
  piles.append(rounds, stack)
}

function renderChoices() {
  const state = publicState()
  const pending = state.pending || {}
  choices.replaceChildren()
  const interactive = canSubmit()
  if (pending.kind === 'rob' && hasAction('resolve_rob')) {
    for (const code of pending.options || []) {
      const meta = robOptionMeta(code)
      if (meta.kind) {
        const button = document.createElement('button')
        button.type = 'button'
        button.className = 'choice hot'
        button.append(lootGlyph(meta.kind))
        const caption = document.createElement('small')
        caption.textContent = meta.label
        button.append(caption)
        button.addEventListener('click', () => prepare('resolve_rob', { choice: code }))
        choices.append(button)
      } else {
        choices.append(cardButton(meta.asset || 'back', meta.label, meta.detail || meta.label, () => {
          prepare('resolve_rob', { choice: code })
        }, true))
      }
    }
  }
  if (pending.kind === 'idea' && hasAction('resolve_idea')) {
    const activeChar = seatCharacter(view.active_speaker_id) || 'belle'
    for (const code of pending.choices || []) {
      const label = ACTION_LABEL[code] || code
      choices.append(cardButton(actionAsset(code, activeChar), label, label, () => {
        prepare('resolve_idea', { idea: code })
      }, true))
    }
  }
  if (pending.kind === 'target' && (pending.max_targets || 1) > 1 && hasAction('resolve_target')) {
    const confirm = document.createElement('span')
    confirm.textContent = `双枪已选 ${pickedTargets.length}/2 · 在行动区确认`
    choices.append(confirm)
  }
  const bar = document.createElement('div')
  bar.className = 'bar'
  if (interactive && hasAction('draw_cards')) {
    const draw = document.createElement('button')
    draw.type = 'button'
    draw.textContent = '弃权摸 3 张'
    draw.addEventListener('click', () => prepare('draw_cards', {}))
    bar.append(draw)
  }
  if (interactive && hasAction('drink_whiskey')) {
    const drink = document.createElement('button')
    drink.type = 'button'
    drink.textContent = '喝威士忌'
    drink.addEventListener('click', () => prepare('drink_whiskey', {}))
    bar.append(drink)
  }
  if (bar.childElementCount) choices.append(bar)
  choices.hidden = choices.childElementCount === 0
}

function findLayoutComponent(node, name) {
  if (!node || typeof node !== 'object') return null
  if (node.kind === 'item') {
    return node.content?.component === name ? node.content : null
  }
  if (Array.isArray(node.children)) {
    for (const child of node.children) {
      const found = findLayoutComponent(child, name)
      if (found) return found
    }
  }
  return null
}

function findStageComponent(directives, name) {
  for (const directive of directives || []) {
    if (directive?.component === name) return directive
    if (directive?.component === 'layout') {
      const found = findLayoutComponent(directive.root, name)
      if (found) return found
    }
  }
  return null
}

function tableHand() {
  const scene = findStageComponent(view?.ui_directives, 'table_scene')
  return scene?.zones?.find((zone) => zone.id === 'hand')?.cards || []
}

function renderHand() {
  const mine = Array.isArray(view?.private_state?.hand) ? view.private_state : null
  const cards = tableHand()
  const state = publicState()
  handEl.replaceChildren()
  if (!mine || cards.length === 0) {
    handEl.hidden = !mine
    if (mine) {
      const title = document.createElement('strong')
      title.textContent = `手牌 · 牌库 ${mine.deck_count ?? 0} · 弃牌 ${mine.discard_count ?? 0}`
      handEl.append(title)
    }
    return
  }
  handEl.hidden = false
  const title = document.createElement('strong')
  title.textContent = `手牌 · 牌库 ${mine.deck_count ?? 0} · 弃牌 ${mine.discard_count ?? 0}`
  const row = document.createElement('div')
  row.id = 'hand-row'
  // 牌桌以实例编号绑定手牌，是否能出牌由当前席位获准的牌号决定。
  function allowedCards(type) {
    const action = canSubmit() && view.allowed_actions.find(a => a.action_type === type)
    return new Set(action?.payload_schema?.properties?.card_id?.enum || [])
  }
  const visibleCards = allowedCards('play_card')
  const hiddenCards = allowedCards('play_hidden')
  cards.forEach(card => {
    const cardId = card.instance_id
    const playable = visibleCards.has(cardId)
    const ghost = state.ghost_can_hide && hiddenCards.has(cardId)
    row.append(cardButton(card.asset_id || 'back', card.alt || '手牌', card.detail, playable ? () => {
      if (ghost) {
        renderGhostDrops(cardId)
        return
      }
      prepare('play_card', { card_id: cardId })
    } : null, playable))
  })
  handEl.append(title, row)
}

function renderGhostDrops(cardId) {
  choices.replaceChildren()
  const face = document.createElement('button')
  face.type = 'button'
  face.className = 'choice hot'
  face.textContent = '明牌打出'
  face.addEventListener('click', () => prepare('play_card', { card_id: cardId }))
  const hidden = document.createElement('button')
  hidden.type = 'button'
  hidden.className = 'choice hot'
  hidden.textContent = '暗置打出'
  hidden.addEventListener('click', () => prepare('play_hidden', { card_id: cardId }))
  choices.hidden = false
  choices.append(face, hidden)
  reportHeight()
}

function renderInspect() {
  const all = view?.private_state?.all_players
  inspect.hidden = !all
  inspect.replaceChildren()
  if (!all) return
  const title = document.createElement('strong')
  title.textContent = '特权检视'
  inspect.append(title)
  for (const [id, secret] of Object.entries(all)) {
    const line = document.createElement('p')
    const cards = (secret.hand_faces || []).map((card) => card.kind).join('、') || '无手牌'
    const purses = (secret.purse_values || []).map((value) => `$${value}`).join('、') || '无钱袋'
    line.textContent = `${seatName(id)}：${cards}；钱袋 ${purses}`
    inspect.append(line)
  }
}

function render() {
  if (!view) return
  if (!canSubmit()) pickedTargets = []
  try {
    renderBanner()
    renderSeats()
    renderTrain()
    renderPiles()
    renderChoices()
    renderHand()
    renderInspect()
  } catch (error) {
    if (banner) banner.textContent = '列车没能画出来，请重新进入这一局'
  }
  reportHeight()
}

window.addEventListener('message', ({ source, data }) => {
  if (source !== parent || !data) return
  if (data.type === 'layout_mode') {
    autoHeight = data.height === 'auto'
    document.documentElement.classList.toggle('allocated', !autoHeight)
    if (autoHeight) reportHeight()
    return
  }
  if (data.type === 'view_sync') {
    view = data.view
    readOnly = data.read_only === true
    render()
    if (scheduler) {
      try {
        if (Number.isFinite(data.speed) && data.speed > 0) scheduler.setSpeed(data.speed)
        scheduler.schedule(data.presentation ?? null, data.speed)
      } catch (error) {}
    }
  }
})

queueSkip?.addEventListener('click', () => {
  if (scheduler) scheduler.skip()
})
document.querySelector('#detail-close')?.addEventListener('click', () => detail?.close())
if (typeof ResizeObserver === 'function') {
  const ro = new ResizeObserver(() => reportHeight())
  if (stage) ro.observe(stage)
  if (queue) ro.observe(queue)
}
parent.postMessage({ type: 'ready' }, '*')
