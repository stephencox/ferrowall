PORTNAME=	ferrowall
DISTVERSION=	0.1.0
PORTREVISION=	1
CATEGORIES=	www
MASTER_SITES=	https://github.com/stephencox/ferrowall/releases/download/v${DISTVERSION}/
DISTFILES=	${PORTNAME}-${DISTVERSION}${EXTRACT_SUFX} \
		${PORTNAME}-ui-${DISTVERSION}${EXTRACT_SUFX}

MAINTAINER=	stephencoxmail@gmail.com
COMMENT=	Web GUI for OPNsense, in Rust and React
WWW=		https://github.com/stephencox/ferrowall

LICENSE=	BSD2CLAUSE
LICENSE_FILE=	${WRKSRC}/LICENSE

ONLY_FOR_ARCHS=	amd64
ONLY_FOR_ARCHS_REASON=	built and checked only on amd64 OPNsense

USES=		cargo
USE_RC_SUBR=	ferrowall

CARGO_BUILD_ARGS=	--package ferrowall-api
CARGO_INSTALL=	no

FERROWALL=	${PREFIX}/ferrowall
HELPERS=	backup configure crash interfaces ipsec opendns openvpn trust vouchers
UI_SRC=		${WRKDIR}/${PORTNAME}-ui-${DISTVERSION}

do-install:
	${MKDIR} ${STAGEDIR}${FERROWALL}/bin ${STAGEDIR}${FERROWALL}/libexec \
		${STAGEDIR}${FERROWALL}/ui \
		${STAGEDIR}${PREFIX}/opnsense/service/conf/actions.d
	${INSTALL_PROGRAM} ${CARGO_TARGET_DIR}/${CARGO_BUILD_TARGET}/release/ferrowall \
		${STAGEDIR}${FERROWALL}/bin
.for helper in ${HELPERS}
	${INSTALL_SCRIPT} ${FILESDIR}/ferrowall-${helper}.php ${STAGEDIR}${FERROWALL}/libexec
.endfor
	${INSTALL_DATA} ${FILESDIR}/actions_ferrowall.conf \
		${STAGEDIR}${PREFIX}/opnsense/service/conf/actions.d
	cd ${UI_SRC} && ${COPYTREE_SHARE} . ${STAGEDIR}${FERROWALL}/ui

# The UI's file names carry content hashes, so the plist lists them as built.
post-install:
	cd ${STAGEDIR}${PREFIX} && ${FIND} ferrowall/ui -type f | ${SORT} >> ${TMPPLIST}

.include <bsd.port.mk>
