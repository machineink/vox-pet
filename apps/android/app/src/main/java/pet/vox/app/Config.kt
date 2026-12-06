package pet.vox.app

/** Where vox.pet signs in, and as which client. Registered with vox.directory. */
data class DirectoryConfig(
    /**
     * The directory's URL, which is also its tokens' `iss`. vox.directory is
     * served from vox.fail until it gets its own domain. Keep it equal to
     * ISSUER in apps/web/src/session.ts and VOX_PET_ISSUER in apps/edge.
     */
    val issuer: String = "https://vox.fail",
    val clientId: String = "vox-pet",
    val redirectUri: String = "pet.vox:/oauth/callback",
    val resource: String = "https://vox.pet/v1",
    val scope: String = "pet",
)

/** The vox.pet API's origin (requests go to `$API/v1/...`). */
const val API = "https://vox.pet"
