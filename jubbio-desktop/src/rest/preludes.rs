/// The statements a web function runs before its request, by request id (see `app_api::expr::run`).
pub fn prelude(id: &str) -> Option<&'static str> {
    match id {
        "2fa.verify2FA#1" => Some(
            r####"const body = { code, method };
if (method === 'app' && sessionId) {
    body.sessionId = sessionId;
}"####,
        ),
        "2fa.deleteAccount#1" => Some(
            r####"const body = { password };
if (twoFactorCode) {
    body.twoFactorCode = twoFactorCode;
}"####,
        ),
        "auditLog.getAuditLogs#1" => Some(
            r####"const cleanParams = {};
if (params.limit)
    cleanParams.limit = params.limit;
if (params.offset !== undefined)
    cleanParams.offset = params.offset;
if (params.action)
    cleanParams.action = params.action;
if (params.target_type)
    cleanParams.target_type = params.target_type;
if (params.actor_id)
    cleanParams.actor_id = params.actor_id;"####,
        ),
        "auditLog.getPermissionAuditLogs#1" => Some(
            r####"const cleanParams = {};
if (params.limit)
    cleanParams.limit = params.limit;
if (params.offset !== undefined)
    cleanParams.offset = params.offset;
if (params.permission_type)
    cleanParams.permission_type = params.permission_type;
if (params.target_type)
    cleanParams.target_type = params.target_type;
if (params.escalation_check !== undefined)
    cleanParams.escalation_check = params.escalation_check;"####,
        ),
        "auditLog.getSecurityAuditLogs#1" => Some(
            r####"const cleanParams = {};
if (params.limit)
    cleanParams.limit = params.limit;
if (params.offset !== undefined)
    cleanParams.offset = params.offset;
if (params.severity)
    cleanParams.severity = params.severity;
if (params.event_type)
    cleanParams.event_type = params.event_type;"####,
        ),
        "auth.AuthAPI.updateProfileFormData#1" => Some(r####"const formData = new FormData();"####),
        "auth.AuthAPI.googleAuth#1" => Some(
            r####"const payload = {
    id_token: idToken,
    ...(referralCode ? { referral_code: referralCode } : {}),
    ...(birthDate ? { birth_date: birthDate } : {}),
    ...(turnstileToken ? { turnstileToken } : {}),
};"####,
        ),
        "changelog.fetchLatestChangelog#1" => Some(
            r####"const platformMap = {
    web: 'web',
    desktop: 'desktop',
    mobile: 'mobile',
    android: 'android',
    ios: 'ios',
};
const platform = platformMap[CLIENT_TYPE] || 'web';"####,
        ),
        // `changelogPlatform()` of the web, written out as fetchLatestChangelog's prelude is
        "changelog.fetchChangelogHistory#1" | "changelog.fetchChangelogEntry#1" => Some(
            r####"const platformMap = {
    web: 'web',
    desktop: 'desktop',
    mobile: 'mobile',
    android: 'android',
    ios: 'ios',
};
const platform = platformMap[CLIENT_TYPE] || 'web';"####,
        ),
        "companion.getCompanionSnapshot#1" => Some(r####"const cached = undefined;"####),
        "developer.updateApplication#1" => Some(r####"const formData = new FormData();"####),
        "developer.updateBotSettings#1" => Some(r####"const formData = new FormData();"####),
        "developer.createSlashCommand#1" => Some(r####"const formData = new FormData();"####),
        "developer.updateSlashCommand#1" => Some(r####"const formData = new FormData();"####),
        "directUploads.prepareDirectUploads#2" => Some(
            r####"const ids = [];
let completed = 0;
const file = files[index];"####,
        ),
        "discovery.getDiscoveryCategories#1" => Some(
            r####"const params = {};
if (options?.selectable)
    params.selectable = 'true';"####,
        ),
        "discovery.getDiscoveryGuilds#1" => Some(
            r####"const params = {};
if (categoryId != null)
    params.category_id = categoryId;
if (cursor)
    params.cursor = cursor;"####,
        ),
        "dm.sendDMToChannel#1" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;
let response;"####,
        ),
        "dm.sendDMToChannel#2" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;
let response;
const form = new FormData();"####,
        ),
        "dm.sendDMToChannel#3" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;
let response;"####,
        ),
        "dm.editDMMessage#1" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const requestBody = { content };
if (payload.mentions) {
    const mentionsObj = {};
    if (payload.mentions.users?.length)
        mentionsObj.users = payload.mentions.users;
    if (payload.mentions.roles?.length)
        mentionsObj.roles = payload.mentions.roles;
    if (payload.mentions.channels?.length)
        mentionsObj.channels = payload.mentions.channels;
    if (payload.mentions.everyone)
        mentionsObj.everyone = true;
    if (Object.keys(mentionsObj).length > 0)
        requestBody.mentions = mentionsObj;
}"####,
        ),
        "dm.createGroupDM#1" => Some(r####"const form = new FormData();"####),
        "dm.updateGroupDM#1" => Some(r####"const form = new FormData();"####),
        "emojis.createGuildEmoji#1" => Some(r####"const formData = new FormData();"####),
        "forum.createForumPost#1" => Some(
            r####"const jsonPayload = payload;
jsonPayload.files = undefined;"####,
        ),
        "forum.createForumPost#2" => Some(r####"const formData = new FormData();"####),
        "forum.createForumPost#3" => Some(
            r####"const jsonPayload = payload;
jsonPayload.files = undefined;"####,
        ),
        // Pagination is driven by Rust; preserve the caller's `before` cursor.
        "forum.getSubscribedPosts#1" => Some(r####"const posts = [];"####),
        "friends.getFriendList#1" => Some(r####"const headers = undefined;"####),
        "gameActivity.GameActivityAPI.detectBatch#1" => Some(
            r####"const body = {
    processes,
    platform,
};
if (gameNames && Object.keys(gameNames).length > 0) {
    body.game_names = gameNames;
}"####,
        ),
        "guilds.searchGuildMembers#1" => Some(
            r####"const params = { query };
if (opts?.exclude)
    params.exclude = opts.exclude;
if (opts?.include)
    params.include = opts.include;"####,
        ),
        "guilds.getGuildMembers#1" => Some(
            r####"const force = Boolean(opts?.force);
const exclude = opts?.exclude;
const include = opts?.include;
const cursor = opts?.cursor;
const flat = opts?.flat;
const channelId = opts?.channelId;
const params = {};
if (cursor)
    params.cursor = cursor;
if (exclude)
    params.exclude = exclude;
if (include)
    params.include = include;
if (flat)
    params.flat = 'true';
const endpoint = channelId
    ? `/api/v1/guilds/${guildId}/members/channel/${channelId}`
    : `/api/v1/guilds/${guildId}/members`;"####,
        ),
        "guilds.getGuildMemberDetail#1" => Some(
            r####"const force = Boolean(opts?.force);
const userInvalidatedAt = 0;"####,
        ),
        "guilds.getMemberEffectivePermissions#1" => Some(r####"const force = Boolean(opts?.force);"####),
        "guilds.listPublicGuilds#1" => Some(
            r####"const params = {};
if (opts?.limit)
    params.limit = opts.limit;
if (opts?.cursor)
    params.cursor = opts.cursor;
if (opts?.query)
    params.query = opts.query;"####,
        ),
        "guilds.updateServerProfile#1" => Some(r####"const formData = new FormData();"####),
        "instanceApi.sendInstanceMessageWithFiles#1" => Some(r####"const formData = new FormData();"####),
        "instanceMessage.sendInstanceChannelMessage#1" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;
let response;"####,
        ),
        "instanceMessage.sendInstanceChannelMessage#2" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;
let response;
const form = new FormData();"####,
        ),
        "instanceMessage.sendInstanceChannelMessage#3" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;
let response;"####,
        ),
        "instanceMessage.editInstanceChannelMessage#1" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const requestBody = { content };
if (payload.mentions) {
    const mentionsObj = {};
    if (payload.mentions.users && payload.mentions.users.length > 0) {
        mentionsObj.users = payload.mentions.users;
    }
    if (payload.mentions.roles && payload.mentions.roles.length > 0) {
        mentionsObj.roles = payload.mentions.roles;
    }
    if (payload.mentions.channels && payload.mentions.channels.length > 0) {
        mentionsObj.channels = payload.mentions.channels;
    }
    if (payload.mentions.everyone === true) {
        mentionsObj.everyone = true;
    }
    if (payload.mentions.mention_here === true) {
        mentionsObj.mention_here = true;
    }
    if (Object.keys(mentionsObj).length > 0) {
        requestBody.mentions = mentionsObj;
    }
}"####,
        ),
        "instanceMessage.getInstanceGuildMembers#1" => Some(
            r####"const { exclude, include, cursor, flat, channelId } = opts || {};
const params = {};
if (cursor)
    params.cursor = cursor;
if (exclude)
    params.exclude = exclude;
if (include)
    params.include = include;
if (flat)
    params.flat = 'true';
const endpoint = channelId
    ? `/api/v1/guilds/${guildId}/members/channel/${channelId}`
    : `/api/v1/guilds/${guildId}/members`;"####,
        ),
        "invites.getInviteByCode#1" => Some(r####"const parsed = parseInviteCode(code);"####),
        "invites.getInviteByCode#2" => Some(r####"const parsed = parseInviteCode(code);"####),
        "invites.joinGuildByInviteCode#1" => Some(r####"const parsed = parseInviteCode(code);"####),
        "message.sendChannelMessage#1" => Some(
            r####"const content = unicodeToShortcode(payload.content);
let response;
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;"####,
        ),
        "message.sendChannelMessage#2" => Some(
            r####"const content = unicodeToShortcode(payload.content);
let response;
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;
const form = new FormData();"####,
        ),
        "message.sendChannelMessage#3" => Some(
            r####"const content = unicodeToShortcode(payload.content);
let response;
const hasFiles = Array.isArray(payload.files) && payload.files.length > 0;"####,
        ),
        "message.editChannelMessage#1" => Some(
            r####"const content = unicodeToShortcode(payload.content);
const requestBody = {
    content: content,
};
if (payload.mentions) {
    const mentionsObj = {};
    if (payload.mentions.users && payload.mentions.users.length > 0) {
        mentionsObj.users = payload.mentions.users;
    }
    if (payload.mentions.roles && payload.mentions.roles.length > 0) {
        mentionsObj.roles = payload.mentions.roles;
    }
    if (payload.mentions.channels && payload.mentions.channels.length > 0) {
        mentionsObj.channels = payload.mentions.channels;
    }
    if (payload.mentions.everyone === true) {
        mentionsObj.everyone = true;
    }
    if (payload.mentions.mention_here === true) {
        mentionsObj.mention_here = true;
    }
    if (Object.keys(mentionsObj).length > 0) {
        requestBody.mentions = mentionsObj;
    }
}"####,
        ),
        "message.forwardMessage#1" => Some(
            r####"const body = { target_channel_id: targetChannelId };
if (targetGuildId)
    body.target_guild_id = targetGuildId;"####,
        ),
        "onboarding.uploadOnboardingAsset#1" => Some(r####"const form = new FormData();"####),
        "reactions.getReactionDetails#1" => Some(
            r####"const params = new URLSearchParams();
const queryString = params.toString();
const url = `/api/v1/messages/${messageId}/reactions${queryString ? `?${queryString}` : ''}`;"####,
        ),
        "search.searchGuildMessages#1" => Some(
            r####"const cleanParams = {};
if (params.content?.trim())
    cleanParams.content = params.content.trim();
if (params.author_id)
    cleanParams.author_id = params.author_id;
if (params.channel_id)
    cleanParams.channel_id = params.channel_id;
if (params.mentions)
    cleanParams.mentions = params.mentions;
if (params.has)
    cleanParams.has = params.has;
if (params.pinned !== undefined)
    cleanParams.pinned = params.pinned;
if (params.from_bot !== undefined)
    cleanParams.from_bot = params.from_bot;
if (params.before)
    cleanParams.before = params.before;
if (params.after)
    cleanParams.after = params.after;
if (params.limit)
    cleanParams.limit = params.limit;
if (params.offset !== undefined)
    cleanParams.offset = params.offset;"####,
        ),
        "search.searchDMMessages#1" => Some(
            r####"const cleanParams = {};
if (params.content?.trim())
    cleanParams.content = params.content.trim();
if (params.author_id)
    cleanParams.author_id = params.author_id;
if (params.mentions)
    cleanParams.mentions = params.mentions;
if (params.has)
    cleanParams.has = params.has;
if (params.pinned !== undefined)
    cleanParams.pinned = params.pinned;
if (params.from_bot !== undefined)
    cleanParams.from_bot = params.from_bot;
if (params.before)
    cleanParams.before = params.before;
if (params.after)
    cleanParams.after = params.after;
if (params.limit)
    cleanParams.limit = params.limit;
if (params.offset !== undefined)
    cleanParams.offset = params.offset;"####,
        ),
        "soundboard.createGuildSound#1" => Some(r####"const fd = new FormData();"####),
        "tenor.getFeaturedGifs#1" => Some(
            r####"const params = { limit: limit.toString(), locale: i18n.language };
if (pos)
    params.pos = pos;"####,
        ),
        "tenor.searchGifs#1" => Some(
            r####"const params = { q: query, limit: limit.toString(), locale: i18n.language };
if (pos)
    params.pos = pos;"####,
        ),
        "tenor.getAutocompleteSuggestions#1" => {
            Some(r####"const params = { q: query, limit: limit.toString(), locale: i18n.language };"####)
        }
        "tenor.getSearchSuggestions#1" => {
            Some(r####"const params = { q: query || '', limit: limit.toString(), locale: i18n.language };"####)
        }
        "tenor.getCategories#1" => Some(r####"const params = { locale: i18n.language };"####),
        "tenor.getTrendingTerms#1" => {
            Some(r####"const params = { limit: limit.toString(), locale: i18n.language };"####)
        }
        "tenor.registerShare#1" => Some(
            r####"const params = { id: gifId, locale: i18n.language };
if (query)
    params.q = query;"####,
        ),
        "user.updateUserProfile#1" => Some(r####"const formData = new FormData();"####),
        "webhooks.updateWebhook#1" => Some(r####"const formData = new FormData();"####),
        "src/components/app/home/dashboard/WeatherWidget.tsx.WeatherWidget.search#1" => Some(
            r####"const name = query.trim();
const picked = suggestions[active >= 0 ? active : 0];"####,
        ),
        "src/components/app/message/MessageComponents.tsx.<module>#2" => Some(r####"let newValues;"####),
        "src/components/app/message/textEditorUtils/useSlashCommandAutocomplete.ts.useSlashCommandAutocomplete#2" => {
            Some(
                r####"const payload = {
    application_id: command.application_id,
    name: command.name,
    guild_id: guildId,
    channel_id: channelId,
};
if (options && options.length > 0) {
    payload.options = options;
}"####,
            )
        }
        "src/components/app/message/textEditorUtils/useSlashCommandAutocomplete.ts.useSlashCommandAutocomplete#3" => {
            Some(
                r####"const payload = {
    application_id: cmd.application_id,
    name: cmd.name,
    guild_id: guildId,
    channel_id: channelId,
    options: [{
            name: optionName,
            type: optionType,
            value: value,
            focused: true
        }]
};"####,
            )
        }
        "src/components/app/server/settings/OwnershipSettings.tsx.OwnershipSettings#1" => {
            Some(r####"const newOwnerId = String(selectedMember.user_id || selectedMember.id);"####)
        }
        "src/components/app/server/settings/OwnershipSettings.tsx.OwnershipSettings#2" => {
            Some(r####"const newOwnerId = String(selectedMember.user_id || selectedMember.id);"####)
        }
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.publish#3" => Some(r####"const entry = entries[index];"####),
        "src/hooks/useAuthStore.ts.refreshToken#1" => Some(
            r####"let timeoutId;
const clientType = isNativeApp ? 'desktop' : 'web';
let refreshToken = undefined;"####,
        ),
        "src/hooks/useAuthStore.ts.bootstrapAuth#1" => Some(
            r####"BOOTSTRAP_STARTED = true;
const clientType = isNativeApp ? 'desktop' : 'web';
let refreshToken = undefined;"####,
        ),
        "src/hooks/useInstanceMessages.ts.useInstanceChat#1" => Some(
            r####"let payload = { content: content.trim() };
if (replyToId) {
    payload.reply_to_id = replyToId;
}
const formData = new FormData();"####,
        ),
        "src/hooks/useInstanceMessages.ts.useInstanceChat#2" => Some(
            r####"let payload = { content: content.trim() };
if (replyToId) {
    payload.reply_to_id = replyToId;
}"####,
        ),
        "src/pages/OAuth2AuthorizePage.tsx.OAuth2AuthorizePage#1" => Some(
            r####"fetchedRef.current = true;
const params = new URLSearchParams();"####,
        ),
        "src/pages/OAuth2AuthorizePage.tsx.OAuth2AuthorizePage#2" => Some(
            r####"const body = { client_id: clientId, scope, permissions, action: 'approve' };
if (redirectUri)
    body.redirect_uri = redirectUri;
if (state)
    body.state = state;
if (selectedServerId)
    body.guild_id = selectedServerId;
if (responseType)
    body.response_type = responseType;
if (codeChallenge)
    body.code_challenge = codeChallenge;
if (codeChallengeMethod)
    body.code_challenge_method = codeChallengeMethod;
const headers = {};
if (effectiveToken)
    headers['Authorization'] = `Bearer ${effectiveToken}`;"####,
        ),
        "src/pages/OAuth2AuthorizePage.tsx.OAuth2AuthorizePage#3" => Some(
            r####"const body = { client_id: clientId, scope, action: 'deny' };
if (redirectUri)
    body.redirect_uri = redirectUri;
if (state)
    body.state = state;
const headers = {};
if (effectiveToken)
    headers['Authorization'] = `Bearer ${effectiveToken}`;"####,
        ),
        "src/pages/SetupInstancePage.tsx.SetupInstancePage#1" => Some(
            r####"const generation = ++lookupGeneration.current;
const normalized = code.toUpperCase().trim();"####,
        ),
        "src/stores/accountStore.ts.fetchAccounts#1" => {
            Some(r####"const clientType = isNativeApp ? 'desktop' : 'web';"####)
        }
        "src/stores/accountStore.ts.switchAccount#1" => Some(
            r####"const clientType = isNativeApp ? 'desktop' : 'web';
const body = {
    session_id: targetAccount.session_id,
};
if (isNativeApp && refreshToken) {
    body.refresh_token = refreshToken;
}"####,
        ),
        "src/stores/instanceStore.ts.loadChannelMessages#1" => Some(
            r####"const params = { limit: 50 };
if (before)
    params.before = before;"####,
        ),
        _ => None,
    }
}
